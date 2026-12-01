//! Image sharing with other applications (docs/partage-video.md).
//!
//! - [`ndi`]: NDI sources sent and received on the network. The NDI runtime (NDI Tools or NDI
//!   Runtime) is loaded at run time, never linked: without it the nodes say what to install.
//! - [`spout`]: Spout senders and receivers (Windows only). The image goes through a DX11 shared
//!   texture, filled and read from CPU memory (no direct GPU interop with wgpu's DX12/Vulkan).
//! - [`v4l2`]: v4l2loopback output (Linux only), a virtual webcam for OBS or a video call.
//!
//! The render thread never waits: outputs read their texture back asynchronously
//! ([`readback::Readback`], one frame of latency) and hand the pixels to a dedicated thread;
//! inputs receive on a dedicated thread and the render thread only takes the last frame
//! ([`input::FrameInput`]).

pub mod ndi;
pub mod spout;
pub mod v4l2;

pub(crate) mod input;
pub(crate) mod output;
pub mod pixels;
pub(crate) mod readback;

pub use pixels::{Frame, PixelLayout};
