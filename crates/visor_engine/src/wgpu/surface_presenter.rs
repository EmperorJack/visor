#[cfg(target_os = "macos")]
use objc::{msg_send, runtime::Object, sel, sel_impl};

use std::sync::Arc;

use anyhow::{Context, Result, bail};
use tao::rwh_06;

use crate::wgpu::handle::WgpuHandle;

#[derive(Debug)]
pub struct SurfacePresenter {
    surface: nannou::wgpu::Surface<'static>,
    surface_format: nannou::wgpu::TextureFormat,
    surface_config: nannou::wgpu::SurfaceConfiguration,
    source_texture_reshaper: Option<nannou::wgpu::TextureReshaper>,
    source_texture_id: Option<nannou::wgpu::TextureViewId>,
    wgpu_handle: Arc<WgpuHandle>,
}

impl SurfacePresenter {
    pub async fn new<W>(wgpu: Arc<WgpuHandle>, window: W, width: u32, height: u32) -> Result<Self>
    where
        W: rwh_06::HasWindowHandle + rwh_06::HasDisplayHandle + Send + Sync + 'static,
    {
        #[cfg(target_os = "macos")]
        let ns_view: *mut Object = match window
            .window_handle()
            .context("Could not get macOS window handle")?
            .as_raw()
        {
            rwh_06::RawWindowHandle::AppKit(handle) => handle.ns_view.as_ptr() as *mut Object,
            _ => bail!("Expected a macOS AppKit window handle"),
        };

        let surface = wgpu
            .instance
            .create_surface(window)
            .context("Could not create GPU surface")?;

        if !wgpu.adapter.is_surface_supported(&surface) {
            bail!("GPU adapter is not compatible with the surface");
        }

        let surface_capabilities = surface.get_capabilities(&wgpu.adapter);

        let surface_format = surface_capabilities
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .or_else(|| surface_capabilities.formats.first().copied())
            .context("GPU surface has no supported texture formats")?;

        let alpha_mode = if surface_capabilities
            .alpha_modes
            .contains(&nannou::wgpu::CompositeAlphaMode::PostMultiplied)
        {
            nannou::wgpu::CompositeAlphaMode::PostMultiplied
        } else {
            surface_capabilities
                .alpha_modes
                .first()
                .copied()
                .context("GPU surface has no supported alpha modes")?
        };

        if !surface_capabilities
            .usages
            .contains(nannou::wgpu::TextureUsages::RENDER_ATTACHMENT)
        {
            bail!("GPU surface does not support rendering attachments");
        }

        if !surface_capabilities
            .present_modes
            .contains(&nannou::wgpu::PresentMode::Fifo)
        {
            bail!("GPU surface does not support FIFO presentation");
        }

        let max_surface_dimension = wgpu.device.limits().max_texture_dimension_2d;

        if width > max_surface_dimension || height > max_surface_dimension {
            bail!(
                "GPU surface size {width}x{height} exceed the device limit of {max_surface_dimension} per dimension"
            );
        }

        let surface_config = nannou::wgpu::SurfaceConfiguration {
            usage: nannou::wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: surface_format,
            width,
            height,
            present_mode: nannou::wgpu::PresentMode::Fifo,
            alpha_mode,
            view_formats: vec![],
            desired_maximum_frame_latency: 1,
        };

        if width > 0 && height > 0 {
            surface.configure(&wgpu.device, &surface_config);
        }

        // Ensure macOS does not color manage the window
        #[cfg(target_os = "macos")]
        Self::set_layer_color_space_raw(ns_view);

        Ok(Self {
            surface,
            surface_format,
            surface_config,
            source_texture_reshaper: None,
            source_texture_id: None,
            wgpu_handle: wgpu,
        })
    }

    #[cfg(target_os = "macos")]
    fn set_layer_color_space_raw(ns_view: *mut Object) {
        #![allow(unexpected_cfgs)]
        unsafe {
            let layer: *mut Object = msg_send![ns_view, layer];
            if layer.is_null() {
                return;
            }

            let _: () = msg_send![layer, setColorspace: std::ptr::null_mut::<std::ffi::c_void>()];
        }
    }

    pub fn set_source_texture(&mut self, texture_view: Option<&nannou::wgpu::TextureView>) {
        let texture_view_id = texture_view.map(|view| view.id());

        if self.source_texture_id == texture_view_id {
            return;
        }

        self.source_texture_reshaper = texture_view.map(|texture_view| {
            nannou::wgpu::TextureReshaper::new(
                &self.wgpu_handle.device,
                texture_view,
                texture_view.info().sample_count,
                texture_view.sample_type(),
                1,
                self.surface_format,
            )
        });
        self.source_texture_id = texture_view_id;
    }

    pub fn present(&self) {
        if self.surface_config.width == 0 || self.surface_config.height == 0 {
            return;
        }

        let Some(source_texture_reshaper) = &self.source_texture_reshaper else {
            return;
        };

        let surface_texture = match self.surface.get_current_texture() {
            Ok(surface_texture) => surface_texture,
            Err(
                error @ (nannou::wgpu::SurfaceError::Lost | nannou::wgpu::SurfaceError::Outdated),
            ) => {
                log::debug!("Reconfiguring display surface: {error}");

                self.surface
                    .configure(&self.wgpu_handle.device, &self.surface_config);

                return;
            }
            Err(nannou::wgpu::SurfaceError::Timeout) => {
                log::debug!("Surface acquisition timed out, skipping frame");

                return;
            }
            Err(nannou::wgpu::SurfaceError::OutOfMemory) => {
                log::error!("Surface error: out of memory");

                panic!("Surface error: out of memory");
            }
        };

        let mut encoder = self.wgpu_handle.device.create_command_encoder(
            &nannou::wgpu::CommandEncoderDescriptor {
                label: Some("Surface presentation encoder"),
            },
        );

        let surface_texture_view = surface_texture
            .texture
            .create_view(&nannou::wgpu::TextureViewDescriptor::default());

        source_texture_reshaper.encode_render_pass(&surface_texture_view, &mut encoder);

        self.wgpu_handle.queue.submit(Some(encoder.finish()));

        surface_texture.present();
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if self.surface_config.width == width && self.surface_config.height == height {
            return;
        }

        self.reconfigure(width, height);
    }

    fn reconfigure(&mut self, width: u32, height: u32) {
        self.surface_config.width = width;
        self.surface_config.height = height;

        if width > 0 && height > 0 {
            self.surface
                .configure(&self.wgpu_handle.device, &self.surface_config);
        }
    }
}
