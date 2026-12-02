//! Media Foundation backend (Windows): webcams and UVC HDMI capture cards through a source
//! reader in synchronous mode, on the capture thread.
//!
//! The four MF functions needed (`MFStartup`, `MFCreateAttributes`, `MFEnumDeviceSources`,
//! `MFCreateSourceReaderFromMediaSource`) are loaded at run time from `mfplat.dll`, `mf.dll` and
//! `mfreadwrite.dll`: projekt.exe imports no extra DLL (scripts/build-windows.sh checks it), and
//! a Windows without Media Foundation (N editions without the Media Feature Pack) gets a clear
//! error instead of a launch failure. The interfaces themselves are called through the `windows`
//! crate (vtables, nothing to link).

use std::cell::Cell;
use std::ffi::{CString, c_void};
use std::sync::OnceLock;

use windows::Win32::Media::MediaFoundation::{
    IMFActivate, IMFAttributes, IMFMediaSource, IMFMediaType, IMFSourceReader, MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME,
    MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
    MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE,
    MF_MT_SUBTYPE, MF_MT_VIDEO_NOMINAL_RANGE, MF_MT_YUV_MATRIX, MF_SOURCE_READER_ALL_STREAMS,
    MF_SOURCE_READER_FIRST_VIDEO_STREAM, MF_SOURCE_READERF_ENDOFSTREAM, MF_SOURCE_READERF_ERROR, MF_VERSION, MFSTARTUP_FULL,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::core::{GUID, HRESULT, Interface, PCSTR, PCWSTR, PWSTR};

use super::{CameraFrame, DeviceInfo, FormatOption, FrameLayout, Mode, PixelFormat, Stream, pack_frame, order_rates};
use crate::YuvMatrix;

type RawFn = unsafe extern "system" fn() -> isize;
type StartupFn = unsafe extern "system" fn(u32, u32) -> HRESULT;
type CreateAttributesFn = unsafe extern "system" fn(*mut *mut c_void, u32) -> HRESULT;
type EnumDeviceSourcesFn = unsafe extern "system" fn(*mut c_void, *mut *mut *mut c_void, *mut u32) -> HRESULT;
type CreateReaderFn = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> HRESULT;

struct Api {
    create_attributes: CreateAttributesFn,
    enum_device_sources: EnumDeviceSourcesFn,
    create_reader: CreateReaderFn,
}

/// Address of `name` in `dll`, loaded once (never unloaded).
fn symbol(dll: &str, name: &str) -> Result<RawFn, String> {
    let wide: Vec<u16> = dll.encode_utf16().chain([0]).collect();
    // SAFETY: NUL-terminated UTF-16 string.
    let module = unsafe { LoadLibraryW(PCWSTR(wide.as_ptr())) }.map_err(|e| format!("{dll}: {e}"))?;
    let c = CString::new(name).map_err(|e| e.to_string())?;
    // SAFETY: NUL-terminated ASCII name, module just loaded.
    unsafe { GetProcAddress(module, PCSTR(c.as_ptr() as *const u8)) }.ok_or_else(|| format!("{dll}: {name}"))
}

fn api() -> Result<&'static Api, String> {
    static API: OnceLock<Result<Api, String>> = OnceLock::new();
    API.get_or_init(|| {
        init_thread();
        let load = || -> Result<Api, String> {
            // SAFETY: the signatures are those of the MF documentation.
            unsafe {
                let startup = std::mem::transmute::<RawFn, StartupFn>(symbol("mfplat.dll", "MFStartup")?);
                let api = Api {
                    create_attributes: std::mem::transmute::<RawFn, CreateAttributesFn>(symbol("mfplat.dll", "MFCreateAttributes")?),
                    enum_device_sources: std::mem::transmute::<RawFn, EnumDeviceSourcesFn>(symbol("mf.dll", "MFEnumDeviceSources")?),
                    create_reader: std::mem::transmute::<RawFn, CreateReaderFn>(symbol("mfreadwrite.dll", "MFCreateSourceReaderFromMediaSource")?),
                };
                startup(MF_VERSION, MFSTARTUP_FULL).ok().map_err(|e| e.to_string())?;
                Ok(api)
            }
        };
        load().map_err(|e| projekt_i18n::t!("camera.error.media_foundation", e = e))
    })
    .as_ref()
    .map_err(|e| e.clone())
}

/// COM in the multithreaded apartment, once per thread.
fn init_thread() {
    thread_local!(static DONE: Cell<bool> = const { Cell::new(false) });
    DONE.with(|d| {
        if !d.get() {
            // SAFETY: plain COM initialisation of the current thread (an already initialised
            // thread answers S_FALSE or RPC_E_CHANGED_MODE, both harmless here).
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            d.set(true);
        }
    });
}

/// Video capture sources of the system.
fn activates() -> Result<Vec<IMFActivate>, String> {
    let api = api()?;
    init_thread();
    let e = |e: windows::core::Error| projekt_i18n::t!("camera.error.media_foundation", e = e);
    // SAFETY: MF calls with valid out pointers; the returned array is freed with CoTaskMemFree
    // after its interfaces are taken over.
    unsafe {
        let mut raw = std::ptr::null_mut();
        (api.create_attributes)(&mut raw, 1).ok().map_err(e)?;
        let attributes = IMFAttributes::from_raw(raw);
        attributes.SetGUID(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID).map_err(e)?;
        let mut array: *mut *mut c_void = std::ptr::null_mut();
        let mut count = 0u32;
        (api.enum_device_sources)(attributes.as_raw(), &mut array, &mut count).ok().map_err(e)?;
        let mut list = Vec::new();
        if !array.is_null() {
            for i in 0..count as usize {
                let p = *array.add(i);
                if !p.is_null() {
                    list.push(IMFActivate::from_raw(p));
                }
            }
            CoTaskMemFree(Some(array as *const c_void));
        }
        Ok(list)
    }
}

fn string(a: &IMFActivate, key: &GUID) -> Option<String> {
    let mut p = PWSTR::null();
    let mut len = 0u32;
    // SAFETY: the string is allocated by MF and freed here.
    unsafe {
        a.GetAllocatedString(key, &mut p, &mut len).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const c_void));
        s
    }
}

pub(super) fn devices(with_formats: bool) -> Vec<DeviceInfo> {
    let Ok(list) = activates() else { return Vec::new() };
    list.iter()
        .filter_map(|a| {
            let id = string(a, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK)?;
            let name = string(a, &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME).unwrap_or_else(|| id.clone());
            let formats = if with_formats { formats_of(a) } else { Vec::new() };
            Some(DeviceInfo { name, id, formats })
        })
        .collect()
}

fn find(id: &str) -> Result<IMFActivate, String> {
    activates()?
        .into_iter()
        .find(|a| string(a, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK).as_deref() == Some(id))
        .ok_or_else(|| projekt_i18n::t!("camera.error.unplugged"))
}

pub(super) fn formats(id: &str) -> Vec<FormatOption> {
    find(id).map(|a| formats_of(&a)).unwrap_or_default()
}

/// Source and reader of a device (the source must be shut down after use).
fn reader(a: &IMFActivate) -> Result<(IMFMediaSource, IMFSourceReader), String> {
    let api = api()?;
    let e = |e: windows::core::Error| projekt_i18n::t!("camera.error.media_foundation", e = e);
    // SAFETY: MF calls with valid pointers; the reader is owned right away.
    unsafe {
        let source: IMFMediaSource = a.ActivateObject().map_err(e)?;
        let mut raw = std::ptr::null_mut();
        if let Err(x) = (api.create_reader)(source.as_raw(), std::ptr::null_mut(), &mut raw).ok() {
            let _ = source.Shutdown();
            return Err(e(x));
        }
        Ok((source, IMFSourceReader::from_raw(raw)))
    }
}

const VIDEO_STREAM: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

/// Native media types of the video stream: (index, format, width, height, rate).
fn native_types(reader: &IMFSourceReader) -> Vec<(u32, PixelFormat, u32, u32, f32)> {
    let mut out = Vec::new();
    for i in 0..1024 {
        // SAFETY: plain MF query; the loop stops at MF_E_NO_MORE_TYPES (or any error).
        let Ok(t) = (unsafe { reader.GetNativeMediaType(VIDEO_STREAM, i) }) else { break };
        if let Some((format, w, h, fps)) = describe(&t) {
            out.push((i, format, w, h, fps));
        }
    }
    out
}

fn describe(t: &IMFMediaType) -> Option<(PixelFormat, u32, u32, f32)> {
    // SAFETY: attribute reads on a valid media type.
    unsafe {
        let subtype = t.GetGUID(&MF_MT_SUBTYPE).ok()?;
        // Video subtypes are FourCC GUIDs: XXXXXXXX-0000-0010-8000-00AA00389B71.
        if subtype.data2 != 0 || subtype.data3 != 0x0010 {
            return None;
        }
        let format = PixelFormat::from_fourcc(subtype.data1)?;
        let size = t.GetUINT64(&MF_MT_FRAME_SIZE).ok()?;
        let (w, h) = ((size >> 32) as u32, size as u32);
        let fps = t.GetUINT64(&MF_MT_FRAME_RATE).ok().map_or(0.0, |r| {
            let (num, den) = ((r >> 32) as u32, r as u32);
            if den == 0 { 0.0 } else { num as f32 / den as f32 }
        });
        Some((format, w, h, fps))
    }
}

fn formats_of(a: &IMFActivate) -> Vec<FormatOption> {
    let Ok((source, reader)) = reader(a) else { return Vec::new() };
    let mut out: Vec<FormatOption> = Vec::new();
    for (_, format, width, height, fps) in native_types(&reader) {
        match out.iter_mut().find(|o| (o.format, o.width, o.height) == (format, width, height)) {
            Some(o) => o.rates.push(fps),
            None => out.push(FormatOption { format, width, height, rates: vec![fps] }),
        }
    }
    for o in out.iter_mut() {
        order_rates(&mut o.rates);
    }
    drop(reader);
    // SAFETY: releases the device opened for the query.
    let _ = unsafe { source.Shutdown() };
    out
}

/// An open Media Foundation stream.
pub(super) struct MfStream {
    source: IMFMediaSource,
    reader: IMFSourceReader,
    mode: Mode,
    stride: Option<usize>,
    matrix: Option<YuvMatrix>,
    full_range: Option<bool>,
}

pub(super) fn open(id: &str, mode: Mode) -> Result<MfStream, String> {
    let a = find(id)?;
    let (source, reader) = reader(&a)?;
    let close = |m: String| {
        // SAFETY: releases the device on failure.
        let _ = unsafe { source.Shutdown() };
        m
    };
    let types = native_types(&reader);
    let candidate = types
        .iter()
        .filter(|t| (t.1, t.2, t.3) == (mode.format, mode.width, mode.height))
        .min_by(|a, b| (a.4 - mode.fps).abs().total_cmp(&(b.4 - mode.fps).abs()));
    let Some(&(index, format, width, height, fps)) = candidate else {
        return Err(close(projekt_i18n::t!("camera.error.format_refused", device = id, format = mode.format.name())));
    };
    let e = |x: windows::core::Error| projekt_i18n::t!("camera.error.media_foundation", e = x);
    // SAFETY: MF calls on the reader just created.
    let stride_matrix = unsafe {
        let t = reader.GetNativeMediaType(VIDEO_STREAM, index).map_err(e);
        match t {
            Ok(t) => {
                let r = reader
                    .SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)
                    .and_then(|_| reader.SetStreamSelection(VIDEO_STREAM, true))
                    .and_then(|_| reader.SetCurrentMediaType(VIDEO_STREAM, None, &t))
                    .map_err(e);
                r.map(|_| {
                    let stride = t.GetUINT32(&MF_MT_DEFAULT_STRIDE).ok().map(|s| (s as i32).unsigned_abs() as usize);
                    let matrix = match t.GetUINT32(&MF_MT_YUV_MATRIX).ok() {
                        Some(1) => Some(YuvMatrix::Bt709),
                        Some(2) => Some(YuvMatrix::Bt601),
                        _ => None,
                    };
                    let range = match t.GetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE).ok() {
                        Some(1) => Some(true),
                        Some(2) => Some(false),
                        _ => None,
                    };
                    (stride, matrix, range)
                })
            }
            Err(m) => Err(m),
        }
    };
    let (stride, matrix, full_range) = stride_matrix.map_err(close)?;
    Ok(MfStream { source, reader, mode: Mode { format, width, height, fps }, stride, matrix, full_range })
}

impl Stream for MfStream {
    fn mode(&self) -> Mode {
        self.mode
    }

    fn next_frame(&mut self) -> Result<Option<CameraFrame>, String> {
        let mut flags = 0u32;
        let mut sample = None;
        // SAFETY: synchronous read on the capture thread; the buffer is unlocked after the copy.
        unsafe {
            self.reader
                .ReadSample(VIDEO_STREAM, 0, None, Some(&mut flags), None, Some(&mut sample))
                .map_err(|x| projekt_i18n::t!("camera.error.media_foundation", e = x))?;
            if flags & (MF_SOURCE_READERF_ERROR.0 as u32 | MF_SOURCE_READERF_ENDOFSTREAM.0 as u32) != 0 {
                return Err(projekt_i18n::t!("camera.error.unplugged"));
            }
            let Some(sample) = sample else { return Ok(None) };
            let Ok(buffer) = sample.ConvertToContiguousBuffer() else { return Ok(None) };
            let mut ptr = std::ptr::null_mut();
            let mut len = 0u32;
            if buffer.Lock(&mut ptr, None, Some(&mut len)).is_err() {
                return Ok(None);
            }
            let bytes = std::slice::from_raw_parts(ptr as *const u8, len as usize);
            let stride = self.stride.filter(|_| self.mode.format != PixelFormat::Mjpeg);
            let frame = pack_frame(self.mode.format, self.mode.width, self.mode.height, stride, bytes).ok();
            let _ = buffer.Unlock();
            Ok(frame.map(|mut f| {
                if f.layout != FrameLayout::Rgba {
                    f.matrix = self.matrix;
                    f.full_range = self.full_range;
                }
                f
            }))
        }
    }
}

impl Drop for MfStream {
    fn drop(&mut self) {
        // SAFETY: releases the device.
        let _ = unsafe { self.source.Shutdown() };
    }
}
