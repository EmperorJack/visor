use nannou::wgpu::{Adapter, Device, Instance, Queue};

#[derive(Debug)]
pub struct WgpuHandle {
    pub(crate) instance: Instance,
    pub(crate) adapter: Adapter,
    pub device: Device,
    pub queue: Queue,
}
