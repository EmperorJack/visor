use std::sync::Arc;

use tao::window::Window;
use uuid::Uuid;

use crate::{
    engine::Engine,
    output_window::{OutputWindow, OutputWindowId},
    wgpu::handle::WgpuHandle,
};

pub struct OutputWindowBuilder {
    id: Option<OutputWindowId>,
    window: Arc<Window>,
}

impl OutputWindowBuilder {
    pub fn new(window: Arc<Window>) -> Self {
        Self { id: None, window }
    }

    pub fn with_id(mut self, id: OutputWindowId) -> Self {
        self.id = Some(id);
        self
    }

    pub fn build(self, engine: &mut Engine) -> &OutputWindow {
        let output_window = engine
            .runtime_handle
            .block_on(self.build_raw(engine.wgpu_handle().clone()));

        engine.manage_output_window(output_window)
    }

    pub async fn build_raw(self, wgpu_handle: Arc<WgpuHandle>) -> OutputWindow {
        let id = self.id.unwrap_or(OutputWindowId(Uuid::new_v4()));

        OutputWindow::new(wgpu_handle, id, self.window).await
    }
}
