//! GPU errors that must not end the process.
//!
//! wgpu reports an error that no error scope captured to the device's uncaptured-error handler,
//! and its default handler panics. Every device Projekt uses gets [`install_error_handler`]:
//! the error is logged and the process keeps running. Out-of-memory is also caught per node
//! during the evaluation (see `Engine::evaluate`), which turns it into an error of that node.

use std::sync::Arc;

/// Installs the handler on `device`: uncaptured errors are logged, never fatal.
pub fn install_error_handler(device: &wgpu::Device) {
    install_error_handler_with(device, |_| {});
}

/// Same as [`install_error_handler`], and `observer` is also called for each uncaptured error.
pub(crate) fn install_error_handler_with(
    device: &wgpu::Device,
    observer: impl Fn(&wgpu::Error) + Send + Sync + 'static,
) {
    device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| {
        report(&error);
        observer(&error);
    }));
}

fn report(error: &wgpu::Error) {
    match error {
        wgpu::Error::OutOfMemory { .. } => {
            log::warn!("GPU out of memory (not captured by a node): {error}")
        }
        _ => log::error!("GPU error (not captured): {error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A validation error reaches the handler and does not panic: the process survives it.
    #[test]
    fn uncaptured_validation_error_is_reported_not_fatal() {
        let Some(engine) = crate::tests::engine() else {
            return;
        };
        let device = engine.device();
        let count = Arc::new(AtomicUsize::new(0));
        let seen = count.clone();
        install_error_handler_with(device, move |_| {
            seen.fetch_add(1, Ordering::SeqCst);
        });
        // A buffer mapped at creation needs a size multiple of COPY_BUFFER_ALIGNMENT (4): invalid.
        let _buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("projekt.test.invalid"),
            size: 3,
            usage: wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: true,
        });
        device.poll(wgpu::PollType::wait_indefinitely()).ok();
        assert!(
            count.load(Ordering::SeqCst) >= 1,
            "the uncaptured error must reach the handler"
        );
    }
}
