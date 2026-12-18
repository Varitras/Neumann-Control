//! Not part of egui. wgpu hands a validation error to the device's handler, which by default
//! ends the program. Configuring a surface can fail that way although nothing is wrong with the
//! app: on DirectX 12 it failed for a window restored after a long time minimized ("Invalid
//! surface"). Such an operation runs here inside an error scope instead, so its caller can make
//! the surface anew.

use std::pin::pin;
use std::task::{Context, Poll, Waker};

/// Runs `operation` and returns the validation error it caused, if any, instead of letting
/// wgpu's handler end the program.
pub(crate) fn validation_error(
    device: &wgpu::Device,
    operation: impl FnOnce(),
) -> Option<wgpu::Error> {
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    operation();
    ready(scope.pop()).flatten()
}

/// The value of a future that is ready at once, as wgpu's native ones are; `None` otherwise.
fn ready<T>(future: impl Future<Output = T>) -> Option<T> {
    let mut context = Context::from_waker(Waker::noop());
    match pin!(future).poll(&mut context) {
        Poll::Ready(value) => Some(value),
        Poll::Pending => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A device on any adapter this machine has, the software one included; `None` without.
    fn device() -> Option<wgpu::Device> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter =
            ready(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))?.ok()?;
        let (device, _queue) =
            ready(adapter.request_device(&wgpu::DeviceDescriptor::default()))?.ok()?;
        Some(device)
    }

    /// A buffer that is mapped for reading and used as a vertex buffer is invalid: without the
    /// scope, wgpu's default handler would panic and end the test.
    #[test]
    fn a_validation_error_is_returned_instead_of_ending_the_program() {
        let Some(device) = device() else {
            eprintln!("no graphics adapter here: nothing to check");
            return;
        };
        let error = validation_error(&device, || {
            let _ = device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 16,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::VERTEX,
                mapped_at_creation: false,
            });
        });
        assert!(
            matches!(error, Some(wgpu::Error::Validation { .. })),
            "{error:?}"
        );
        let fine = validation_error(&device, || {
            let _ = device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 16,
                usage: wgpu::BufferUsages::VERTEX,
                mapped_at_creation: false,
            });
        });
        assert!(fine.is_none(), "{fine:?}");
    }
}
