//! Ultraleap LeapC (Gemini 5.x hand tracking service), loaded at run time.
//!
//! LeapC is never linked: `libLeapC.so` (Linux) or `LeapC.dll` (Windows) is loaded on demand
//! from `PROJEKT_LEAPC_LIBRARY` (a file), the install folders of the Ultraleap Hand Tracking
//! service, then the system search path (`PATH` on Windows). Without it, the Leap Motion node
//! says what to install and Projekt runs as usual.
//!
//! Only the exported C functions are used; the structures below are declared as in the public
//! `LeapC.h` of the Ultraleap tracking SDK (64-bit layout, checked by the size tests). Source:
//! `Packages/Tracking/Core/Runtime/Plugins/iOS/LeapC.framework/Headers/LeapC.h` of the official
//! repository `ultraleap/UnityPlugin` (fetched on 2026-12-04; its `@since` tags reach 7.3.1,
//! and every structure and enum used here is tagged 5.x or earlier). The copy from the older
//! `leapmotion/LeapC-samples` (3.x) still has `tip_velocity`, `stabilized_tip_position`,
//! `interaction_box_size` and `interaction_box_center`, which the current header dropped:
//! Projekt follows the current header. Only the fields read by Projekt matter, but every
//! structure keeps the complete layout of the header.
//!
//! The header wraps every structure in `#pragma pack(1)` (on every platform): the structures
//! are `#[repr(C, packed)]`, without padding, and their fields are copied before use, never
//! borrowed. Sizes and offsets checked against the `LeapC.h` installed by Gemini 5.17.1
//! (2026-12-08): a plain `repr(C)` read `pHands` 4 bytes too far and crashed on the first hand.

use std::ffi::c_void;
use std::path::PathBuf;

/// Name of the library file.
#[cfg(windows)]
pub const LIBRARY_NAME: &str = "LeapC.dll";
#[cfg(not(windows))]
pub const LIBRARY_NAME: &str = "libLeapC.so";

/// Variable naming the library file, checked first.
pub const LIBRARY_VAR: &str = "PROJEKT_LEAPC_LIBRARY";

/// `eLeapRS`: result of the LeapC calls.
pub type LeapRs = u32;
pub const RS_SUCCESS: LeapRs = 0;
pub const RS_TIMEOUT: LeapRs = 0xE201_0004;
pub const RS_NOT_CONNECTED: LeapRs = 0xE201_0005;

/// `eLeapEventType`.
pub mod event {
    pub const NONE: u32 = 0;
    pub const CONNECTION: u32 = 1;
    pub const CONNECTION_LOST: u32 = 2;
    pub const DEVICE: u32 = 3;
    pub const DEVICE_FAILURE: u32 = 4;
    pub const POLICY: u32 = 5;
    pub const TRACKING: u32 = 0x100;
    pub const DEVICE_LOST: u32 = 0x104;
    pub const DEVICE_STATUS_CHANGE: u32 = 0x107;
}

/// `eLeapPolicyFlag`.
pub mod policy {
    pub const BACKGROUND_FRAMES: u64 = 0x0000_0001;
    pub const IMAGES: u64 = 0x0000_0002;
    pub const OPTIMIZE_HMD: u64 = 0x0000_0004;
    pub const ALLOW_PAUSE_RESUME: u64 = 0x0000_0008;
    pub const MAP_POINTS: u64 = 0x0000_0080;
    pub const OPTIMIZE_SCREENTOP: u64 = 0x0000_0100;
}

/// `eLeapTrackingMode` (`LeapSetTrackingMode`, Gemini 5.x).
pub mod tracking_mode {
    pub const DESKTOP: u32 = 0;
    pub const HMD: u32 = 1;
    pub const SCREENTOP: u32 = 2;
}

/// `eLeapHandType`.
pub const HAND_LEFT: u32 = 0;
pub const HAND_RIGHT: u32 = 1;

/// `eLeapDeviceStatus` bits that mean the device is not usable.
pub const DEVICE_STATUS_STREAMING: u32 = 0x0000_0001;
pub const DEVICE_STATUS_PAUSED: u32 = 0x0000_0002;

/// `LEAP_CONNECTION`, `LEAP_DEVICE`: opaque handles.
pub type LeapConnection = *mut c_void;

/// `LEAP_VECTOR`.
#[repr(C, packed)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LeapVector {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// `LEAP_QUATERNION`.
#[repr(C, packed)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LeapQuaternion {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

/// `LEAP_BONE`.
#[repr(C, packed)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LeapBone {
    /// Base of the bone, closer to the heart.
    pub prev_joint: LeapVector,
    /// End of the bone, further from the heart.
    pub next_joint: LeapVector,
    pub width: f32,
    pub rotation: LeapQuaternion,
}

/// `LEAP_DIGIT`: `bones` is the union `{ metacarpal, proximal, intermediate, distal }`. The
/// thumb has a zero length metacarpal.
#[repr(C, packed)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LeapDigit {
    pub finger_id: i32,
    pub bones: [LeapBone; 4],
    pub is_extended: u32,
}

/// `LEAP_PALM`.
#[repr(C, packed)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LeapPalm {
    pub position: LeapVector,
    pub stabilized_position: LeapVector,
    pub velocity: LeapVector,
    pub normal: LeapVector,
    pub width: f32,
    pub direction: LeapVector,
    pub orientation: LeapQuaternion,
}

/// `LEAP_HAND`: `digits` is the union `{ thumb, index, middle, ring, pinky }`.
#[repr(C, packed)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LeapHand {
    pub id: u32,
    pub flags: u32,
    /// `eLeapHandType`: [`HAND_LEFT`] or [`HAND_RIGHT`].
    pub type_: u32,
    pub confidence: f32,
    /// Microseconds.
    pub visible_time: u64,
    pub pinch_distance: f32,
    pub grab_angle: f32,
    pub pinch_strength: f32,
    pub grab_strength: f32,
    pub palm: LeapPalm,
    pub digits: [LeapDigit; 5],
    pub arm: LeapBone,
}

/// `LEAP_FRAME_HEADER`.
#[repr(C, packed)]
#[derive(Debug, Clone, Copy)]
pub struct LeapFrameHeader {
    pub reserved: *mut c_void,
    pub frame_id: i64,
    /// Microseconds, `LeapGetNow` clock.
    pub timestamp: i64,
}

/// `LEAP_TRACKING_EVENT`.
#[repr(C, packed)]
#[derive(Debug, Clone, Copy)]
pub struct LeapTrackingEvent {
    pub info: LeapFrameHeader,
    pub tracking_frame_id: i64,
    pub n_hands: u32,
    pub p_hands: *const LeapHand,
    /// Frames per second of the device.
    pub framerate: f32,
}

/// `LEAP_DEVICE_REF`.
#[repr(C, packed)]
#[derive(Debug, Clone, Copy)]
pub struct LeapDeviceRef {
    pub handle: *mut c_void,
    pub id: u32,
}

/// `LEAP_CONNECTION_EVENT`.
#[repr(C, packed)]
#[derive(Debug, Clone, Copy)]
pub struct LeapConnectionEvent {
    /// `eLeapServiceDisposition`.
    pub flags: u32,
}

/// `LEAP_DEVICE_EVENT`.
#[repr(C, packed)]
#[derive(Debug, Clone, Copy)]
pub struct LeapDeviceEvent {
    pub flags: u32,
    pub device: LeapDeviceRef,
    /// `eLeapDeviceStatus`.
    pub status: u32,
}

/// `LEAP_DEVICE_STATUS_CHANGE_EVENT`.
#[repr(C, packed)]
#[derive(Debug, Clone, Copy)]
pub struct LeapDeviceStatusChangeEvent {
    pub device: LeapDeviceRef,
    pub last_status: u32,
    pub status: u32,
}

/// `LEAP_DEVICE_FAILURE_EVENT`.
#[repr(C, packed)]
#[derive(Debug, Clone, Copy)]
pub struct LeapDeviceFailureEvent {
    pub status: u32,
    pub h_device: *mut c_void,
}

/// `LEAP_CONNECTION_MESSAGE`: `event` is the union of the event pointers, to read according to
/// `type_` ([`event`]).
#[repr(C, packed)]
#[derive(Debug, Clone, Copy)]
pub struct LeapConnectionMessage {
    pub size: u32,
    pub type_: u32,
    pub event: *const c_void,
    pub device_id: u32,
}

impl Default for LeapConnectionMessage {
    fn default() -> Self {
        Self { size: std::mem::size_of::<Self>() as u32, type_: event::NONE, event: std::ptr::null(), device_id: 0 }
    }
}

/// The functions of LeapC used by Projekt.
pub struct Library {
    _lib: libloading::Library,
    /// File loaded.
    pub path: String,
    pub create_connection: unsafe extern "C" fn(*const c_void, *mut LeapConnection) -> LeapRs,
    pub open_connection: unsafe extern "C" fn(LeapConnection) -> LeapRs,
    pub poll_connection: unsafe extern "C" fn(LeapConnection, u32, *mut LeapConnectionMessage) -> LeapRs,
    pub close_connection: unsafe extern "C" fn(LeapConnection),
    pub destroy_connection: unsafe extern "C" fn(LeapConnection),
    pub set_policy_flags: unsafe extern "C" fn(LeapConnection, u64, u64) -> LeapRs,
    /// `LeapSetTrackingMode`, absent from older 5.x services.
    pub set_tracking_mode: Option<unsafe extern "C" fn(LeapConnection, u32) -> LeapRs>,
}

/// Files tried, in order.
pub fn candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(p) = std::env::var_os(LIBRARY_VAR).filter(|p| !p.is_empty()) {
        out.push(PathBuf::from(p));
    }
    if cfg!(windows) {
        for var in ["ProgramFiles", "ProgramW6432"] {
            if let Some(dir) = std::env::var_os(var).filter(|p| !p.is_empty()) {
                let ultraleap = PathBuf::from(dir).join("Ultraleap");
                for sub in ["LeapSDK/lib/x64", "TrackingService/bin", "Tracking Service/bin", ""] {
                    out.push(ultraleap.join(sub).join(LIBRARY_NAME));
                }
            }
        }
        // The system search path, PATH included.
        out.push(PathBuf::from(LIBRARY_NAME));
    } else {
        for name in ["libLeapC.so", "libLeapC.so.5"] {
            out.push(PathBuf::from(name));
        }
        for dir in [
            "/usr/lib/ultraleap-hand-tracking-service",
            "/usr/share/doc/ultraleap-hand-tracking-service",
            "/usr/share/doc/ultraleap-hand-tracking-service/lib",
            "/usr/share/doc/ultraleap-hand-tracking-service/lib/x64",
            "/opt/ultraleap/LeapSDK/lib",
            "/opt/ultraleap/LeapSDK/lib/x64",
            "/usr/local/lib",
            "/usr/lib",
            "/usr/lib/x86_64-linux-gnu",
        ] {
            out.push(PathBuf::from(dir).join(LIBRARY_NAME));
        }
    }
    out
}

/// Loads the first library found among `paths`. The error says what to install.
pub fn load_from(paths: &[PathBuf]) -> Result<Library, String> {
    let mut last = String::new();
    for p in paths {
        // SAFETY: loading LeapC runs its initializers, which have no requirement.
        match unsafe { libloading::Library::new(p) } {
            Ok(lib) => return bind(lib, p.display().to_string()),
            Err(e) => last = e.to_string(),
        }
    }
    log_missing(&last);
    Err(projekt_i18n::t!("node.channels.leap_motion.error.no_library", library = LIBRARY_NAME, variable = LIBRARY_VAR))
}

fn log_missing(detail: &str) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| eprintln!("[projekt] LeapC not found ({detail})"));
}

fn bind(lib: libloading::Library, path: String) -> Result<Library, String> {
    macro_rules! sym {
        ($name:literal) => {
            // SAFETY: the type is the one of `LeapC.h` for this exported function.
            match unsafe { lib.get($name) } {
                Ok(s) => *s,
                Err(_) => {
                    let name = String::from_utf8_lossy(&$name[..$name.len() - 1]).into_owned();
                    return Err(projekt_i18n::t!("node.channels.leap_motion.error.symbol", path = path, name = name));
                }
            }
        };
    }
    // SAFETY: same type as in `LeapC.h`; optional, older services lack it.
    let set_tracking_mode = unsafe { lib.get(b"LeapSetTrackingMode\0") }.ok().map(|s| *s);
    Ok(Library {
        create_connection: sym!(b"LeapCreateConnection\0"),
        open_connection: sym!(b"LeapOpenConnection\0"),
        poll_connection: sym!(b"LeapPollConnection\0"),
        close_connection: sym!(b"LeapCloseConnection\0"),
        destroy_connection: sym!(b"LeapDestroyConnection\0"),
        set_policy_flags: sym!(b"LeapSetPolicyFlags\0"),
        set_tracking_mode,
        path,
        _lib: lib,
    })
}

#[cfg(test)]
mod tests {
    use std::mem::{offset_of, size_of};

    use super::*;

    /// Sizes and offsets of `LeapC.h` (ultraleap/UnityPlugin, 64-bit), see the module documentation.
    #[test]
    #[cfg(target_pointer_width = "64")]
    fn leapc_struct_layouts_match_the_header() {
        assert_eq!(size_of::<LeapVector>(), 12);
        assert_eq!(size_of::<LeapQuaternion>(), 16);
        assert_eq!(size_of::<LeapBone>(), 44);
        assert_eq!(offset_of!(LeapBone, rotation), 28);
        assert_eq!(size_of::<LeapDigit>(), 184);
        assert_eq!(offset_of!(LeapDigit, is_extended), 180);
        assert_eq!(size_of::<LeapPalm>(), 80);
        assert_eq!(offset_of!(LeapPalm, direction), 52);
        assert_eq!(size_of::<LeapHand>(), 1084);
        assert_eq!(offset_of!(LeapHand, visible_time), 16);
        assert_eq!(offset_of!(LeapHand, palm), 40);
        assert_eq!(offset_of!(LeapHand, digits), 120);
        assert_eq!(offset_of!(LeapHand, arm), 1040);
        assert_eq!(size_of::<LeapFrameHeader>(), 24);
        assert_eq!(size_of::<LeapTrackingEvent>(), 48);
        assert_eq!(offset_of!(LeapTrackingEvent, n_hands), 32);
        assert_eq!(offset_of!(LeapTrackingEvent, p_hands), 36);
        assert_eq!(offset_of!(LeapTrackingEvent, framerate), 44);
        assert_eq!(size_of::<LeapDeviceRef>(), 12);
        assert_eq!(size_of::<LeapDeviceEvent>(), 20);
        assert_eq!(offset_of!(LeapDeviceEvent, status), 16);
        assert_eq!(size_of::<LeapDeviceStatusChangeEvent>(), 20);
        assert_eq!(size_of::<LeapDeviceFailureEvent>(), 12);
        assert_eq!(size_of::<LeapConnectionMessage>(), 20);
        assert_eq!(offset_of!(LeapConnectionMessage, event), 8);
        assert_eq!(offset_of!(LeapConnectionMessage, device_id), 16);
    }

    /// Values of the enumerations used, as in `LeapC.h` (ultraleap/UnityPlugin).
    #[test]
    fn leapc_enum_values_match_the_header() {
        // eLeapEventType
        assert_eq!(
            [event::NONE, event::CONNECTION, event::CONNECTION_LOST, event::DEVICE, event::DEVICE_FAILURE, event::POLICY],
            [0, 1, 2, 3, 4, 5]
        );
        assert_eq!([event::TRACKING, event::DEVICE_LOST, event::DEVICE_STATUS_CHANGE], [0x100, 0x104, 0x107]);
        // eLeapPolicyFlag
        assert_eq!(
            [policy::BACKGROUND_FRAMES, policy::IMAGES, policy::OPTIMIZE_HMD, policy::ALLOW_PAUSE_RESUME, policy::MAP_POINTS, policy::OPTIMIZE_SCREENTOP],
            [0x1, 0x2, 0x4, 0x8, 0x80, 0x100]
        );
        // eLeapTrackingMode, eLeapHandType, eLeapDeviceStatus
        assert_eq!([tracking_mode::DESKTOP, tracking_mode::HMD, tracking_mode::SCREENTOP], [0, 1, 2]);
        assert_eq!([HAND_LEFT, HAND_RIGHT], [0, 1]);
        assert_eq!([DEVICE_STATUS_STREAMING, DEVICE_STATUS_PAUSED], [0x1, 0x2]);
        // eLeapRS
        assert_eq!([RS_SUCCESS, RS_TIMEOUT, RS_NOT_CONNECTED], [0, 0xE201_0004, 0xE201_0005]);
    }

    #[test]
    fn leapc_missing_library_gives_a_clear_error() {
        let err = load_from(&[PathBuf::from("/nonexistent/projekt/libLeapC.so")]).err().expect("no library there");
        assert!(err.contains("Gemini"), "{err}");
        assert!(err.contains(LIBRARY_NAME), "{err}");
    }

    #[test]
    fn leapc_candidates_include_the_service_folders() {
        let c = candidates();
        assert!(c.iter().any(|p| p.ends_with(LIBRARY_NAME)));
        #[cfg(not(windows))]
        assert!(c.iter().any(|p| p.starts_with("/usr/lib/ultraleap-hand-tracking-service")));
    }
}
