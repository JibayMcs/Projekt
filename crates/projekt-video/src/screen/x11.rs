//! X11 capture: RandR monitors and `_NET_CLIENT_LIST` windows, core `GetImage` (MIT-SHM when
//! the server shares memory with us), XFixes cursor image. Pure Rust protocol (x11rb), no
//! libxcb nor libX11 needed.

use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::randr::{self, ConnectionExt as _};
use x11rb::protocol::shm::{self, ConnectionExt as _};
use x11rb::protocol::xfixes::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, ImageFormat, ImageOrder, MapState};
use x11rb::rust_connection::RustConnection;

use super::{CaptureOptions, GrabError, Grabber, PixelLayout, SourceInfo, SourceKind, blend_cursor, region_error, to_bgra};

/// True in a Wayland session.
pub fn wayland_session() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var("XDG_SESSION_TYPE").is_ok_and(|t| t.eq_ignore_ascii_case("wayland"))
}

pub fn platform_note() -> Option<String> {
    wayland_session().then(|| projekt_i18n::t!("screen.note.wayland"))
}

fn connect() -> Result<(RustConnection, usize), String> {
    if std::env::var_os("DISPLAY").is_none() {
        return Err(if wayland_session() { projekt_i18n::t!("screen.error.wayland_only") } else { projekt_i18n::t!("screen.error.no_display") });
    }
    x11rb::connect(None).map_err(|e| projekt_i18n::t!("screen.error.x11_connect", e = e))
}

fn atom(conn: &RustConnection, name: &str) -> Result<u32, String> {
    Ok(conn.intern_atom(false, name.as_bytes()).map_err(x11_error)?.reply().map_err(x11_error)?.atom)
}

fn x11_error(e: impl std::fmt::Display) -> String {
    projekt_i18n::t!("screen.error.x11", e = e)
}

/// Title of a window: `_NET_WM_NAME` (UTF-8), else `WM_NAME`.
fn title(conn: &RustConnection, window: u32, net_wm_name: u32, utf8: u32) -> String {
    let get = |property: u32, kind: u32| {
        conn.get_property(false, window, property, kind, 0, 1024).ok().and_then(|c| c.reply().ok()).map(|r| r.value).unwrap_or_default()
    };
    let utf = get(net_wm_name, utf8);
    if !utf.is_empty() {
        return String::from_utf8_lossy(&utf).trim().to_string();
    }
    // WM_NAME is Latin-1 (STRING) for most clients.
    get(AtomEnum::WM_NAME.into(), AtomEnum::STRING.into()).iter().map(|&b| char::from(b)).collect::<String>().trim().to_string()
}

pub fn list() -> Result<Vec<SourceInfo>, String> {
    let (conn, n) = connect()?;
    let screen = &conn.setup().roots[n];
    let root = screen.root;
    let mut sources = Vec::new();
    let monitors = conn
        .extension_information(randr::X11_EXTENSION_NAME)
        .ok()
        .flatten()
        .and_then(|_| conn.randr_get_monitors(root, true).ok())
        .and_then(|c| c.reply().ok())
        .map(|r| r.monitors)
        .unwrap_or_default();
    for (i, m) in monitors.iter().enumerate() {
        let name = conn
            .get_atom_name(m.name)
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|r| String::from_utf8_lossy(&r.name).into_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("{}", i + 1));
        sources.push(SourceInfo {
            kind: SourceKind::Screen,
            id: format!("monitor:{name}"),
            name,
            x: i32::from(m.x),
            y: i32::from(m.y),
            width: u32::from(m.width),
            height: u32::from(m.height),
            primary: m.primary,
            handle: i as u64,
        });
    }
    if sources.is_empty() {
        // No RandR: the whole X screen.
        sources.push(SourceInfo {
            kind: SourceKind::Screen,
            name: format!("{}", n + 1),
            id: format!("x11-screen:{n}"),
            x: 0,
            y: 0,
            width: u32::from(screen.width_in_pixels),
            height: u32::from(screen.height_in_pixels),
            primary: true,
            handle: u64::MAX,
        });
    }
    let client_list = atom(&conn, "_NET_CLIENT_LIST")?;
    let net_wm_name = atom(&conn, "_NET_WM_NAME")?;
    let utf8 = atom(&conn, "UTF8_STRING")?;
    let windows: Vec<u32> = conn
        .get_property(false, root, client_list, AtomEnum::WINDOW, 0, 4096)
        .ok()
        .and_then(|c| c.reply().ok())
        .and_then(|r| r.value32().map(|v| v.collect()))
        .unwrap_or_default();
    for w in windows {
        // Minimized or withdrawn windows have no image.
        let viewable = conn.get_window_attributes(w).ok().and_then(|c| c.reply().ok()).is_some_and(|a| a.map_state == MapState::VIEWABLE);
        if !viewable {
            continue;
        }
        let Some(g) = conn.get_geometry(w).ok().and_then(|c| c.reply().ok()) else { continue };
        let Some(t) = conn.translate_coordinates(w, root, 0, 0).ok().and_then(|c| c.reply().ok()) else { continue };
        let name = title(&conn, w, net_wm_name, utf8);
        if name.is_empty() || g.width < 2 || g.height < 2 {
            continue;
        }
        sources.push(SourceInfo {
            kind: SourceKind::Window,
            name,
            id: format!("x11:{w:#x}"),
            x: i32::from(t.dst_x),
            y: i32::from(t.dst_y),
            width: u32::from(g.width),
            height: u32::from(g.height),
            primary: false,
            handle: u64::from(w),
        });
    }
    Ok(sources)
}

/// Shared memory segment attached to the X server.
struct Segment {
    seg: shm::Seg,
    address: *mut libc::c_void,
    size: usize,
}

impl Segment {
    fn new(conn: &RustConnection, size: usize) -> Option<Segment> {
        // SAFETY: plain System V calls; the address is checked before use and detached on drop.
        unsafe {
            let id = libc::shmget(libc::IPC_PRIVATE, size, libc::IPC_CREAT | 0o600);
            if id < 0 {
                return None;
            }
            let address = libc::shmat(id, std::ptr::null(), libc::SHM_RDONLY);
            if address as isize == -1 {
                libc::shmctl(id, libc::IPC_RMID, std::ptr::null_mut());
                return None;
            }
            let seg = conn.generate_id().ok();
            let attached = seg.and_then(|s| conn.shm_attach(s, id as u32, false).ok()).is_some_and(|c| c.check().is_ok());
            // Removed once both sides detach.
            libc::shmctl(id, libc::IPC_RMID, std::ptr::null_mut());
            if !attached {
                libc::shmdt(address);
                return None;
            }
            Some(Segment { seg: seg.unwrap(), address, size })
        }
    }

    fn release(self, conn: &RustConnection) {
        let _ = conn.shm_detach(self.seg).map(|c| c.check());
        // SAFETY: the address came from shmat and is not used afterwards.
        unsafe {
            libc::shmdt(self.address);
        }
    }
}

// The segment is only used on the capture thread that owns it.
unsafe impl Send for Segment {}

enum Target {
    /// Area of the root window (a monitor, or the whole screen).
    Area { x: i32, y: i32, width: u32, height: u32 },
    Window(u32),
}

struct X11Grabber {
    conn: RustConnection,
    root: u32,
    target: Target,
    /// None: MIT-SHM unavailable (remote server), core `GetImage`.
    shm: Option<Option<Segment>>,
    xfixes: bool,
    name: String,
}

pub fn open(source: &SourceInfo) -> Result<Box<dyn Grabber>, String> {
    let (conn, n) = connect()?;
    let root = conn.setup().roots[n].root;
    let target = match source.kind {
        SourceKind::Screen => Target::Area { x: source.x, y: source.y, width: source.width, height: source.height },
        SourceKind::Window => Target::Window(source.handle as u32),
    };
    let shm_ok = conn.extension_information(shm::X11_EXTENSION_NAME).ok().flatten().is_some()
        && conn.shm_query_version().ok().and_then(|c| c.reply().ok()).is_some()
        && !std::env::var("DISPLAY").unwrap_or_default().split(':').next().is_some_and(|host| !host.is_empty() && host != "localhost" && host != "unix");
    let xfixes = conn.extension_information(xfixes::X11_EXTENSION_NAME).ok().flatten().is_some()
        && conn.xfixes_query_version(4, 0).ok().and_then(|c| c.reply().ok()).is_some();
    Ok(Box::new(X11Grabber { conn, root, target, shm: shm_ok.then_some(None), xfixes, name: source.name.clone() }))
}

impl X11Grabber {
    fn lost(&self) -> GrabError {
        GrabError::Lost(projekt_i18n::t!("screen.error.window_gone", name = self.name))
    }

    /// Pixels of the drawable area, as 32-bit words with the visual's layout.
    fn image(&mut self, drawable: u32, x: i32, y: i32, w: u32, h: u32) -> Result<(Vec<u8>, u8, u32), GrabError> {
        let size = (w * h * 4) as usize;
        if self.shm.is_some() {
            let mut segment = self.shm.take().flatten();
            if let Some(s) = segment.take_if(|s| s.size < size) {
                s.release(&self.conn);
            }
            if segment.is_none() {
                segment = Segment::new(&self.conn, size);
            }
            // No segment: MIT-SHM refused, `self.shm` stays None (core GetImage from now on).
            if let Some(seg) = segment {
                let reply = match self.conn.shm_get_image(drawable, x as i16, y as i16, w as u16, h as u16, !0, ImageFormat::Z_PIXMAP.into(), seg.seg, 0) {
                    Ok(cookie) => cookie.reply(),
                    Err(e) => {
                        self.shm = Some(Some(seg));
                        return Err(GrabError::Failed(x11_error(e)));
                    }
                };
                match reply {
                    Ok(r) => {
                        let len = (r.size as usize).min(size);
                        // SAFETY: the server wrote the image into our attached segment, which
                        // holds at least `seg.size >= size >= len` bytes.
                        let data = unsafe { std::slice::from_raw_parts(seg.address as *const u8, len) }.to_vec();
                        self.shm = Some(Some(seg));
                        return Ok((data, r.depth, r.visual));
                    }
                    Err(x11rb::errors::ReplyError::X11Error(e)) => {
                        self.shm = Some(Some(seg));
                        return Err(self.drawable_error(e));
                    }
                    // Connection trouble with shared memory (other host, sandbox): core GetImage.
                    Err(_) => seg.release(&self.conn),
                }
            }
        }
        let r = self
            .conn
            .get_image(ImageFormat::Z_PIXMAP, drawable, x as i16, y as i16, w as u16, h as u16, !0)
            .map_err(|e| GrabError::Failed(x11_error(e)))?
            .reply();
        match r {
            Ok(r) => Ok((r.data, r.depth, r.visual)),
            Err(x11rb::errors::ReplyError::X11Error(e)) => Err(self.drawable_error(e)),
            Err(e) => Err(GrabError::Failed(x11_error(e))),
        }
    }

    /// Error of a grab: the window is gone, or (still there) the area cannot be read, for
    /// instance a window partly off the screen without a compositor.
    fn drawable_error(&self, e: x11rb::x11_utils::X11Error) -> GrabError {
        if let Target::Window(w) = self.target {
            let viewable = self.conn.get_window_attributes(w).ok().and_then(|c| c.reply().ok()).is_some_and(|a| a.map_state == MapState::VIEWABLE);
            if !viewable {
                return self.lost();
            }
            return GrabError::Failed(projekt_i18n::t!("screen.error.window_unreadable", name = self.name, e = format!("{:?}", e.error_kind)));
        }
        GrabError::Failed(x11_error(format!("{:?}", e.error_kind)))
    }

    /// Memory layout of the pixels of `visual` at `depth`.
    fn layout(&self, depth: u8, visual: u32) -> Option<PixelLayout> {
        let setup = self.conn.setup();
        let bpp = setup.pixmap_formats.iter().find(|f| f.depth == depth).map(|f| f.bits_per_pixel)?;
        if bpp != 32 {
            return None;
        }
        let v = setup.roots.iter().flat_map(|s| &s.allowed_depths).flat_map(|d| &d.visuals).find(|v| v.visual_id == visual);
        // A drawable fetched with the root visual may report visual 0: assume the usual masks.
        let (red_mask, green_mask, blue_mask) = v.map_or((0xff_0000, 0xff00, 0xff), |v| (v.red_mask, v.green_mask, v.blue_mask));
        Some(PixelLayout { little_endian: setup.image_byte_order == ImageOrder::LSB_FIRST, red_mask, green_mask, blue_mask })
    }
}

impl Grabber for X11Grabber {
    fn grab(&mut self, options: &CaptureOptions) -> Result<(u32, u32, Vec<u8>), GrabError> {
        let (drawable, base_x, base_y, width, height) = match self.target {
            Target::Area { x, y, width, height } => (self.root, x, y, width, height),
            Target::Window(w) => {
                let viewable = self.conn.get_window_attributes(w).ok().and_then(|c| c.reply().ok()).is_some_and(|a| a.map_state == MapState::VIEWABLE);
                let g = self.conn.get_geometry(w).ok().and_then(|c| c.reply().ok());
                match g {
                    Some(g) if viewable => (w, 0, 0, u32::from(g.width), u32::from(g.height)),
                    _ => return Err(self.lost()),
                }
            }
        };
        let region = options.region;
        let (rx, ry, w, h) = region.clip(width, height).ok_or_else(|| GrabError::Failed(region_error(&region, width, height)))?;
        let (x, y) = (base_x + rx as i32, base_y + ry as i32);
        let (data, depth, visual) = self.image(drawable, x, y, w, h)?;
        let layout = self.layout(depth, visual).ok_or_else(|| GrabError::Failed(projekt_i18n::t!("screen.error.depth", depth = depth)))?;
        let mut frame = to_bgra(&data, w, h, (w * 4) as usize, layout).ok_or_else(|| GrabError::Failed(projekt_i18n::t!("screen.error.depth", depth = depth)))?;
        if options.cursor && self.xfixes {
            // Origin of the captured area on the root window.
            let origin = match self.target {
                Target::Area { .. } => Some((x, y)),
                Target::Window(win) => self
                    .conn
                    .translate_coordinates(win, self.root, x as i16, y as i16)
                    .ok()
                    .and_then(|c| c.reply().ok())
                    .map(|t| (i32::from(t.dst_x), i32::from(t.dst_y))),
            };
            let cursor = self.conn.xfixes_get_cursor_image().ok().and_then(|c| c.reply().ok());
            if let (Some((ox, oy)), Some(c)) = (origin, cursor) {
                let cx = i32::from(c.x) - i32::from(c.xhot) - ox;
                let cy = i32::from(c.y) - i32::from(c.yhot) - oy;
                blend_cursor(&mut frame, (w, h), (cx, cy), (u32::from(c.width), u32::from(c.height)), &c.cursor_image);
            }
        }
        Ok((w, h, frame))
    }
}

impl Drop for X11Grabber {
    fn drop(&mut self) {
        if let Some(Some(s)) = self.shm.take() {
            s.release(&self.conn);
        }
    }
}
