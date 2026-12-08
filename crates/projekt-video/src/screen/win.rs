//! Windows capture: DXGI Desktop Duplication for the screens (GDI `BitBlt` when duplication is
//! refused, for instance in a remote session), GDI `PrintWindow` with `PW_RENDERFULLCONTENT`
//! for the windows (browsers and other GPU-drawn windows included, even when covered). The
//! cursor is drawn with `DrawIconEx` (Desktop Duplication leaves it out).

use std::ffi::c_void;

use windows::Win32::Foundation::{HMODULE, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, Interface};

use super::{CaptureOptions, GrabError, Grabber, SourceInfo, SourceKind, region_error};

/// `PW_RENDERFULLCONTENT` (Windows 8.1 and later): asks DWM for the full content of the window,
/// GPU-drawn parts included. Not declared by the `windows` crate.
const PW_RENDERFULLCONTENT: PRINT_WINDOW_FLAGS = PRINT_WINDOW_FLAGS(2);

fn utf16_text(text: &[u16]) -> String {
    let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    String::from_utf16_lossy(&text[..end])
}

/// Attached DXGI outputs: (adapter index, output index, description).
fn outputs() -> Vec<(u32, u32, DXGI_OUTPUT_DESC)> {
    let mut found = Vec::new();
    // SAFETY: COM calls with valid arguments; failures end the enumeration.
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else { return found };
        let mut a = 0;
        while let Ok(adapter) = factory.EnumAdapters1(a) {
            let mut o = 0;
            while let Ok(output) = adapter.EnumOutputs(o) {
                if let Ok(desc) = output.GetDesc()
                    && desc.AttachedToDesktop.as_bool()
                {
                    found.push((a, o, desc));
                }
                o += 1;
            }
            a += 1;
        }
    }
    found
}

fn rect_size(r: &RECT) -> (u32, u32) {
    ((r.right - r.left).max(0) as u32, (r.bottom - r.top).max(0) as u32)
}

unsafe extern "system" fn collect_window(hwnd: HWND, list: LPARAM) -> BOOL {
    // SAFETY: `list` is the vector passed by `list()` for the time of EnumWindows.
    let list = unsafe { &mut *(list.0 as *mut Vec<HWND>) };
    list.push(hwnd);
    BOOL(1)
}

/// Rectangle of a window on the desktop, without the invisible resize borders of Windows 10.
fn window_rect(hwnd: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    // SAFETY: valid output pointers of the right size.
    unsafe {
        if DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, (&mut r as *mut RECT).cast(), size_of::<RECT>() as u32).is_ok() {
            return Some(r);
        }
        GetWindowRect(hwnd, &mut r).ok().map(|_| r)
    }
}

fn capturable(hwnd: HWND) -> bool {
    // SAFETY: plain queries on a window handle.
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return false;
        }
        if GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0 {
            return false;
        }
        // Cloaked windows (other virtual desktops, suspended UWP apps) are not shown.
        let mut cloaked = 0u32;
        let ok = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, (&mut cloaked as *mut u32).cast(), 4).is_ok();
        !(ok && cloaked != 0)
    }
}

pub fn list() -> Result<Vec<SourceInfo>, String> {
    let mut sources = Vec::new();
    for (a, o, desc) in outputs() {
        let name = utf16_text(&desc.DeviceName);
        let name = name.trim_start_matches("\\\\.\\").to_string();
        let r = desc.DesktopCoordinates;
        let (width, height) = rect_size(&r);
        sources.push(SourceInfo {
            kind: SourceKind::Screen,
            id: format!("monitor:{name}"),
            name,
            x: r.left,
            y: r.top,
            width,
            height,
            primary: r.left == 0 && r.top == 0,
            handle: (u64::from(a) << 16) | u64::from(o),
        });
    }
    let mut windows: Vec<HWND> = Vec::new();
    // SAFETY: the callback only pushes into `windows`, alive for the whole call.
    let _ = unsafe { EnumWindows(Some(collect_window), LPARAM(&mut windows as *mut Vec<HWND> as isize)) };
    for hwnd in windows {
        if !capturable(hwnd) {
            continue;
        }
        let mut text = [0u16; 512];
        // SAFETY: the buffer is valid for its length.
        let n = unsafe { GetWindowTextW(hwnd, &mut text) };
        let name = String::from_utf16_lossy(&text[..n.max(0) as usize]).trim().to_string();
        let Some(r) = window_rect(hwnd) else { continue };
        let (width, height) = rect_size(&r);
        if name.is_empty() || width < 2 || height < 2 {
            continue;
        }
        sources.push(SourceInfo {
            kind: SourceKind::Window,
            name,
            id: format!("hwnd:{:#x}", hwnd.0 as usize),
            x: r.left,
            y: r.top,
            width,
            height,
            primary: false,
            handle: hwnd.0 as usize as u64,
        });
    }
    Ok(sources)
}

pub fn open(source: &SourceInfo) -> Result<Box<dyn Grabber>, String> {
    match source.kind {
        SourceKind::Window => Ok(Box::new(WindowGrabber { hwnd: HWND(source.handle as usize as *mut c_void), name: source.name.clone() })),
        SourceKind::Screen => {
            let area = (source.x, source.y, source.width, source.height);
            // Duplication refused (remote session, too many duplications): GDI instead.
            match DxgiGrabber::new(source) {
                Ok(g) => Ok(Box::new(g)),
                Err(_) => Ok(Box::new(GdiScreenGrabber { area })),
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// GDI helpers.

/// Memory DC with a 32-bit top-down DIB section selected, its pixels readable as BGRX.
struct Dib {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut u8,
    width: u32,
    height: u32,
}

impl Dib {
    fn new(width: u32, height: u32) -> Result<Dib, String> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        // SAFETY: valid header; the bits pointer is owned by the bitmap until DeleteObject.
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                return Err(gdi_error("CreateCompatibleDC"));
            }
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bitmap = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(b) if !bits.is_null() => b,
                _ => {
                    let _ = DeleteDC(dc);
                    return Err(gdi_error("CreateDIBSection"));
                }
            };
            let previous = SelectObject(dc, bitmap.into());
            Ok(Dib { dc, bitmap, previous, bits: bits.cast(), width, height })
        }
    }

    fn pixels(&self) -> &[u8] {
        // SAFETY: the DIB section holds width * height 32-bit pixels, rows packed (32-bit rows
        // need no padding).
        unsafe { std::slice::from_raw_parts(self.bits, (self.width * self.height * 4) as usize) }
    }

    fn pixels_mut(&mut self) -> &mut [u8] {
        // SAFETY: as in `pixels`, and `&mut self` gives exclusive access.
        unsafe { std::slice::from_raw_parts_mut(self.bits, (self.width * self.height * 4) as usize) }
    }

    /// Copy of the area (`x`, `y`, `w`, `h`) as packed BGRA with alpha 255.
    fn read(&self, x: u32, y: u32, w: u32, h: u32) -> Vec<u8> {
        // SAFETY: GDI calls are done: flush them before reading the bits.
        unsafe {
            let _ = GdiFlush();
        }
        let src = self.pixels();
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for row in y..y + h {
            let start = ((row * self.width + x) * 4) as usize;
            out.extend_from_slice(&src[start..start + (w * 4) as usize]);
        }
        for p in out.as_chunks_mut::<4>().0 {
            p[3] = 255;
        }
        out
    }
}

impl Drop for Dib {
    fn drop(&mut self) {
        // SAFETY: objects created in `new`, released once.
        unsafe {
            SelectObject(self.dc, self.previous);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

fn gdi_error(step: &str) -> String {
    projekt_i18n::t!("screen.error.gdi", e = format!("{step}: {}", windows::core::Error::from_thread()))
}

/// Cursor shown, and its top-left corner on the desktop (hot spot removed).
fn cursor() -> Option<(HCURSOR, i32, i32)> {
    let mut info = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
    // SAFETY: valid structures; the icon bitmaps returned by GetIconInfo are released.
    unsafe {
        GetCursorInfo(&mut info).ok()?;
        if info.flags.0 & CURSOR_SHOWING.0 == 0 || info.hCursor.is_invalid() {
            return None;
        }
        let mut icon = ICONINFO::default();
        GetIconInfo(HICON(info.hCursor.0), &mut icon).ok()?;
        if !icon.hbmMask.is_invalid() {
            let _ = DeleteObject(icon.hbmMask.into());
        }
        if !icon.hbmColor.is_invalid() {
            let _ = DeleteObject(icon.hbmColor.into());
        }
        Some((info.hCursor, info.ptScreenPos.x - icon.xHotspot as i32, info.ptScreenPos.y - icon.yHotspot as i32))
    }
}

/// Draws the cursor into a DIB whose top-left pixel is at (`origin_x`, `origin_y`) on the desktop.
fn draw_cursor(dib: &Dib, origin_x: i32, origin_y: i32) {
    if let Some((c, x, y)) = cursor() {
        // SAFETY: valid DC and cursor handle.
        unsafe {
            let _ = DrawIconEx(dib.dc, x - origin_x, y - origin_y, HICON(c.0), 0, 0, 0, None, DI_NORMAL);
        }
    }
}

/// Draws the cursor over a packed BGRA frame (DXGI path): the pixels under the cursor go through
/// a small DIB where GDI draws it, then come back.
fn draw_cursor_over(frame: &mut [u8], width: u32, height: u32, origin_x: i32, origin_y: i32) {
    const BOX: u32 = 128;
    let Some((c, x, y)) = cursor() else { return };
    let (bx, by) = (x - origin_x, y - origin_y);
    if bx >= width as i32 || by >= height as i32 || bx + BOX as i32 <= 0 || by + BOX as i32 <= 0 {
        return;
    }
    let Ok(mut dib) = Dib::new(BOX, BOX) else { return };
    let copy = |dib_pixels: &mut [u8], frame: &mut [u8], to_dib: bool| {
        for row in 0..BOX as i32 {
            let fy = by + row;
            if fy < 0 || fy >= height as i32 {
                continue;
            }
            let x0 = bx.max(0);
            let x1 = (bx + BOX as i32).min(width as i32);
            if x1 <= x0 {
                continue;
            }
            let f = ((fy as u32 * width + x0 as u32) * 4) as usize;
            let d = ((row as u32 * BOX + (x0 - bx) as u32) * 4) as usize;
            let n = ((x1 - x0) * 4) as usize;
            if to_dib {
                dib_pixels[d..d + n].copy_from_slice(&frame[f..f + n]);
            } else {
                frame[f..f + n].copy_from_slice(&dib_pixels[d..d + n]);
                for p in frame[f..f + n].as_chunks_mut::<4>().0 {
                    p[3] = 255;
                }
            }
        }
    };
    copy(dib.pixels_mut(), frame, true);
    // SAFETY: valid DC and cursor handle; GdiFlush before reading the bits back.
    unsafe {
        let _ = DrawIconEx(dib.dc, 0, 0, HICON(c.0), 0, 0, 0, None, DI_NORMAL);
        let _ = GdiFlush();
    }
    copy(dib.pixels_mut(), frame, false);
}

// ---------------------------------------------------------------------------------------------
// Windows.

struct WindowGrabber {
    hwnd: HWND,
    name: String,
}

impl Grabber for WindowGrabber {
    fn grab(&mut self, options: &CaptureOptions) -> Result<(u32, u32, Vec<u8>), GrabError> {
        let lost = || GrabError::Lost(projekt_i18n::t!("screen.error.window_gone", name = self.name));
        // SAFETY: plain queries on a window handle (a stale handle makes them fail).
        let alive = unsafe { IsWindow(Some(self.hwnd)).as_bool() && !IsIconic(self.hwnd).as_bool() };
        if !alive {
            return Err(lost());
        }
        // PrintWindow draws the whole window, including the invisible borders of GetWindowRect.
        let mut full = RECT::default();
        // SAFETY: valid output pointer.
        unsafe { GetWindowRect(self.hwnd, &mut full) }.map_err(|_| lost())?;
        let visible = window_rect(self.hwnd).unwrap_or(full);
        let (fw, fh) = rect_size(&full);
        let (vw, vh) = rect_size(&visible);
        if fw == 0 || fh == 0 || vw == 0 || vh == 0 {
            return Err(lost());
        }
        let region = options.region;
        let (rx, ry, w, h) = region.clip(vw, vh).ok_or_else(|| GrabError::Failed(region_error(&region, vw, vh)))?;
        let dib = Dib::new(fw, fh).map_err(GrabError::Failed)?;
        // SAFETY: valid window and DC.
        let printed = unsafe { PrintWindow(self.hwnd, dib.dc, PW_RENDERFULLCONTENT) };
        if !printed.as_bool() {
            return Err(GrabError::Failed(gdi_error("PrintWindow")));
        }
        if options.cursor {
            draw_cursor(&dib, full.left, full.top);
        }
        // Offset of the visible frame inside the printed one.
        let (ox, oy) = ((visible.left - full.left).max(0) as u32, (visible.top - full.top).max(0) as u32);
        let (x, y) = ((ox + rx).min(fw - 1), (oy + ry).min(fh - 1));
        let (w, h) = (w.min(fw - x), h.min(fh - y));
        Ok((w, h, dib.read(x, y, w, h)))
    }
}

// ---------------------------------------------------------------------------------------------
// Screens.

/// Screen captured with GDI (fallback when Desktop Duplication is refused).
struct GdiScreenGrabber {
    area: (i32, i32, u32, u32),
}

impl Grabber for GdiScreenGrabber {
    fn grab(&mut self, options: &CaptureOptions) -> Result<(u32, u32, Vec<u8>), GrabError> {
        let (sx, sy, sw, sh) = self.area;
        let region = options.region;
        let (rx, ry, w, h) = region.clip(sw, sh).ok_or_else(|| GrabError::Failed(region_error(&region, sw, sh)))?;
        let dib = Dib::new(w, h).map_err(GrabError::Failed)?;
        let (x, y) = (sx + rx as i32, sy + ry as i32);
        // SAFETY: the screen DC is released below; valid destination DC.
        unsafe {
            let screen = GetDC(None);
            let copied = BitBlt(dib.dc, 0, 0, w as i32, h as i32, Some(screen), x, y, SRCCOPY | CAPTUREBLT);
            ReleaseDC(None, screen);
            copied.map_err(|e| GrabError::Failed(projekt_i18n::t!("screen.error.gdi", e = e)))?;
        }
        if options.cursor {
            draw_cursor(&dib, x, y);
        }
        Ok((w, h, dib.read(0, 0, w, h)))
    }
}

/// Screen captured with DXGI Desktop Duplication.
struct DxgiGrabber {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    duplication: IDXGIOutputDuplication,
    /// Copy of the last desktop image, readable by the CPU (None until the first frame).
    staging: Option<ID3D11Texture2D>,
    /// Desktop rectangle of the output.
    area: (i32, i32, u32, u32),
}

fn dxgi_error(e: windows::core::Error) -> String {
    projekt_i18n::t!("screen.error.dxgi", e = e.message())
}

impl DxgiGrabber {
    fn new(source: &SourceInfo) -> Result<DxgiGrabber, String> {
        let (a, o) = ((source.handle >> 16) as u32, (source.handle & 0xffff) as u32);
        // SAFETY: COM calls with valid arguments and output pointers.
        unsafe {
            let factory = CreateDXGIFactory1::<IDXGIFactory1>().map_err(dxgi_error)?;
            let adapter = factory.EnumAdapters1(a).map_err(dxgi_error)?;
            let output = adapter.EnumOutputs(o).map_err(dxgi_error)?;
            let output1: IDXGIOutput1 = output.cast().map_err(dxgi_error)?;
            let (mut device, mut context) = (None, None);
            D3D11CreateDevice(
                &adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
            .map_err(dxgi_error)?;
            let device: ID3D11Device = device.ok_or_else(|| projekt_i18n::t!("screen.error.dxgi", e = "D3D11CreateDevice"))?;
            let context = context.ok_or_else(|| projekt_i18n::t!("screen.error.dxgi", e = "D3D11CreateDevice"))?;
            let duplication = output1.DuplicateOutput(&device).map_err(dxgi_error)?;
            Ok(DxgiGrabber { device, context, duplication, staging: None, area: (source.x, source.y, source.width, source.height) })
        }
    }

    /// Takes the next desktop image into `staging`, if the desktop changed.
    fn acquire(&mut self, timeout_ms: u32) -> Result<(), GrabError> {
        let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
        let mut resource: Option<IDXGIResource> = None;
        // SAFETY: valid output pointers; every acquired frame is released below.
        let acquired = unsafe { self.duplication.AcquireNextFrame(timeout_ms, &mut info, &mut resource) };
        match acquired {
            Ok(()) => {}
            Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => return Ok(()),
            // Mode change, full-screen application, secure desktop (UAC, lock screen).
            Err(e) if e.code() == DXGI_ERROR_ACCESS_LOST => return Err(GrabError::Lost(dxgi_error(e))),
            Err(e) => return Err(GrabError::Failed(dxgi_error(e))),
        }
        let result = (|| -> windows::core::Result<()> {
            let Some(resource) = resource else { return Ok(()) };
            // Only the pointer moved: the image did not change.
            if info.LastPresentTime == 0 && self.staging.is_some() {
                return Ok(());
            }
            let texture: ID3D11Texture2D = resource.cast()?;
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            // SAFETY: valid output structure.
            unsafe { texture.GetDesc(&mut desc) };
            let fits = self.staging.as_ref().is_some_and(|s| {
                let mut d = D3D11_TEXTURE2D_DESC::default();
                // SAFETY: valid output structure.
                unsafe { s.GetDesc(&mut d) };
                (d.Width, d.Height, d.Format) == (desc.Width, desc.Height, desc.Format)
            });
            if !fits {
                desc.Usage = D3D11_USAGE_STAGING;
                desc.BindFlags = 0;
                desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
                desc.MiscFlags = 0;
                desc.MipLevels = 1;
                desc.ArraySize = 1;
                desc.SampleDesc = DXGI_SAMPLE_DESC { Count: 1, Quality: 0 };
                let mut staging = None;
                // SAFETY: valid description and output pointer.
                unsafe { self.device.CreateTexture2D(&desc, None, Some(&mut staging))? };
                self.staging = staging;
            }
            if let Some(s) = &self.staging {
                // SAFETY: same size and format.
                unsafe { self.context.CopyResource(s, &texture) };
            }
            Ok(())
        })();
        // SAFETY: a frame was acquired above.
        let _ = unsafe { self.duplication.ReleaseFrame() };
        result.map_err(|e| GrabError::Failed(dxgi_error(e)))
    }
}

impl Grabber for DxgiGrabber {
    fn grab(&mut self, options: &CaptureOptions) -> Result<(u32, u32, Vec<u8>), GrabError> {
        // The first image may take a moment; later ones only come when the desktop changes.
        self.acquire(if self.staging.is_none() { 500 } else { 0 })?;
        let Some(staging) = self.staging.clone() else {
            return Err(GrabError::Failed(projekt_i18n::t!("screen.error.dxgi", e = "DXGI_ERROR_WAIT_TIMEOUT")));
        };
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: valid output structure.
        unsafe { staging.GetDesc(&mut desc) };
        if desc.Format != DXGI_FORMAT_B8G8R8A8_UNORM {
            return Err(GrabError::Failed(projekt_i18n::t!("screen.error.dxgi", e = format!("{:?}", desc.Format))));
        }
        let (sw, sh) = (desc.Width, desc.Height);
        let region = options.region;
        let (rx, ry, w, h) = region.clip(sw, sh).ok_or_else(|| GrabError::Failed(region_error(&region, sw, sh)))?;
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: staging texture with CPU read access.
        unsafe { self.context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped)) }.map_err(|e| GrabError::Failed(dxgi_error(e)))?;
        let pitch = mapped.RowPitch as usize;
        let mut frame = Vec::with_capacity((w * h * 4) as usize);
        {
            // SAFETY: the mapping holds `sh` rows of `RowPitch` bytes.
            let src = unsafe { std::slice::from_raw_parts(mapped.pData.cast::<u8>(), pitch * sh as usize) };
            for row in ry..ry + h {
                let start = row as usize * pitch + rx as usize * 4;
                frame.extend_from_slice(&src[start..start + w as usize * 4]);
            }
        }
        // SAFETY: mapped above.
        unsafe { self.context.Unmap(&staging, 0) };
        for p in frame.as_chunks_mut::<4>().0 {
            p[3] = 255;
        }
        if options.cursor {
            draw_cursor_over(&mut frame, w, h, self.area.0 + rx as i32, self.area.1 + ry as i32);
        }
        Ok((w, h, frame))
    }
}
