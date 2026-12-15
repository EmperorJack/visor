use std::sync::Arc;

use anyhow::{Context, Result};
use nannou::wgpu::TextureView;
use tao::{dpi::PhysicalSize, window::Window};
use uuid::Uuid;

use crate::wgpu::{handle::WgpuHandle, surface_presenter::SurfacePresenter};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OutputWindowId(pub Uuid);

#[derive(Debug)]
pub struct OutputWindow {
    id: OutputWindowId,
    window: Arc<Window>,
    surface_presenter: SurfacePresenter,
}

impl OutputWindow {
    pub(crate) async fn new(
        wgpu_handle: Arc<WgpuHandle>,
        id: OutputWindowId,
        window: Arc<Window>,
    ) -> Result<Self> {
        let size = window.inner_size();

        let surface_presenter =
            SurfacePresenter::new(wgpu_handle, window.clone(), size.width, size.height)
                .await
                .context("Could not create surface presenter")?;

        Ok(Self {
            id,
            window,
            surface_presenter,
        })
    }

    pub fn id(&self) -> &OutputWindowId {
        &self.id
    }

    pub fn window(&self) -> &Arc<Window> {
        &self.window
    }

    pub fn resize_surface(&mut self, size: PhysicalSize<u32>) {
        self.surface_presenter.resize(size.width, size.height);
    }

    pub fn set_source_texture(&mut self, texture_view: Option<&TextureView>) {
        self.surface_presenter.set_source_texture(texture_view);
    }

    pub(crate) fn present(&mut self) {
        self.surface_presenter.present();
    }
}
