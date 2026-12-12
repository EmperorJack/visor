use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, OnceLock},
};

use deno_core::Extension;
use indexmap::IndexMap;
use tao::window::WindowId;
use tokio::{
    runtime::{Handle, Runtime},
    sync::oneshot,
};

use crate::{
    output_window::{OutputWindow, OutputWindowId},
    output_window_manager::OutputWindowManager,
    plugin::{LoadedPlugin, Plugin, load_plugin},
    sketch::{Sketch, SketchId},
    sketch_runtime::init_startup_snapshot,
    sketch_store::SketchStore,
    sketch_worker::SketchUpdateResult,
    store::{ENGINE_STORE, Store},
    wgpu::{
        handle::WgpuHandle,
        render_texture::{RenderTexture, RenderTextureId},
    },
};

static PLUGINS_CELL: OnceLock<Vec<LoadedPlugin>> = OnceLock::new();

pub struct Engine {
    _runtime: Option<Runtime>,
    pub(crate) runtime_handle: Handle,
    sketches: IndexMap<SketchId, Sketch>,
    sketch_store_buffer: HashMap<SketchId, SketchStore>,
    sketch_update_receivers: Vec<oneshot::Receiver<SketchUpdateResult>>,
    render_textures: IndexMap<RenderTextureId, RenderTexture>,
    output_window_manager: OutputWindowManager,
    wgpu_handle: Arc<WgpuHandle>,
}

impl Engine {
    pub fn new(
        runtime_handle: Option<Handle>,
        plugins: Vec<Box<dyn Plugin>>,
        linked_plugin_paths: Vec<PathBuf>,
    ) -> Self {
        log::info!(
            "Starting Visor Engine {} on {} ({})",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH,
        );

        let (runtime, runtime_handle) = runtime_handle
            .map(|runtime_handle| (None, runtime_handle))
            .unwrap_or_else(|| {
                let runtime = tokio::runtime::Builder::new_multi_thread()
                    .enable_all()
                    .build()
                    .expect("Unexpected: could not create tokio runtime");

                let runtime_handle = runtime.handle().clone();

                (Some(runtime), runtime_handle)
            });

        assert!(
            matches!(
                runtime_handle.runtime_flavor(),
                tokio::runtime::RuntimeFlavor::MultiThread
            ),
            "A multi-thread Tokio runtime is required to run Visor"
        );

        let compiled_plugins: Vec<LoadedPlugin> =
            plugins.into_iter().map(LoadedPlugin::Compiled).collect();

        let linked_plugins: Vec<LoadedPlugin> = linked_plugin_paths
            .into_iter()
            .map(|path| {
                let plugin = unsafe { load_plugin(&path) }.unwrap_or_else(|_| {
                    panic!(
                        "Unexpected: could not load plugin at path {}",
                        path.display()
                    )
                });

                LoadedPlugin::Linked(plugin)
            })
            .collect();

        let all_plugins: Vec<LoadedPlugin> =
            compiled_plugins.into_iter().chain(linked_plugins).collect();

        init_startup_snapshot(
            all_plugins
                .iter()
                .map(|plugin| plugin.extension())
                .collect(),
        );

        PLUGINS_CELL.get_or_init(|| all_plugins);

        let wgpu_instance = nannou::wgpu::Instance::default();

        let wgpu_handle = runtime_handle.block_on(async {
            let adapter = wgpu_instance
                .request_adapter(&nannou::wgpu::RequestAdapterOptions {
                    power_preference: nannou::wgpu::PowerPreference::HighPerformance,
                    compatible_surface: None,
                    force_fallback_adapter: false,
                })
                .await
                .expect("Unexpected: could not request wgpu adapter");

            let (device, queue) = adapter
                .request_device(
                    &nannou::wgpu::DeviceDescriptor {
                        required_features: nannou::wgpu::Features::empty(),
                        required_limits: nannou::wgpu::Limits::default(),
                        label: None,
                    },
                    None,
                )
                .await
                .expect("Unexpected: could not connect to wgpu device");

            Arc::new(WgpuHandle {
                instance: wgpu_instance,
                adapter,
                device,
                queue,
            })
        });

        let output_window_manager = OutputWindowManager::new();

        let mut engine = Engine {
            _runtime: runtime,
            runtime_handle,
            sketches: Default::default(),
            sketch_store_buffer: Default::default(),
            sketch_update_receivers: Default::default(),
            render_textures: Default::default(),
            output_window_manager,
            wgpu_handle,
        };

        for plugin in Self::plugins() {
            plugin.build(&mut engine, &ENGINE_STORE);
        }

        log::info!("{} plugins loaded", Self::plugins().len());

        log::info!("Visor Engine ready");

        engine
    }

    pub fn update(&mut self) {
        self.ensure_sketches_built();

        for plugin in Self::plugins() {
            plugin.before_engine_update(self, &ENGINE_STORE);
        }

        let mut sketch_stores = self.take_sketch_stores();

        for sketch in self
            .sketches
            .values()
            .filter(|sketch| sketch.is_enabled() && sketch.is_built())
        {
            let store = sketch_stores
                .remove(sketch.id())
                .expect("Unexpected: could not find sketch store");

            self.sketch_update_receivers
                .push(sketch.request_update(store));
        }

        self.runtime_handle.block_on(async {
            for receiver in self.sketch_update_receivers.drain(..) {
                let result = receiver
                    .await
                    .expect("Unexpected: error occurred during sketch update");

                self.sketches
                    .get_mut(&result.id)
                    .expect("Unexpected: could not find sketch")
                    .set_errors(result.compile_error, result.runtime_error);

                sketch_stores.insert(result.id, result.store);
            }
        });

        self.set_sketch_stores(sketch_stores);

        let mut encoder = self.wgpu_handle.device.create_command_encoder(
            &nannou::wgpu::CommandEncoderDescriptor {
                label: Some("Engine texture render encoder"),
            },
        );

        self.ensure_sketches_built();

        for plugin in Self::plugins() {
            plugin.before_engine_render(self, &ENGINE_STORE, &mut encoder);
        }

        for sketch in self.sketches.values().filter(|sketch| sketch.is_enabled()) {
            if let Some(render_texture_id) = sketch.get_target_render_texture_id() {
                let render_texture = self
                    .render_textures
                    .get_mut(render_texture_id)
                    .expect("Engine error: no render texture found for given id");

                render_texture.render(&sketch.draw().inner, &mut encoder);
            }
        }

        self.ensure_sketches_built();

        for plugin in Self::plugins() {
            plugin.after_engine_render(self, &ENGINE_STORE, &mut encoder);
        }

        self.wgpu_handle.queue.submit(Some(encoder.finish()));

        self.output_window_manager.present();

        self.ensure_sketches_built();

        for plugin in Self::plugins() {
            plugin.after_engine_update(self, &ENGINE_STORE);
        }
    }

    // TODO: this is now run quite a bit, can we do it more efficiently?
    // Otherwise, can we build sketches when they are managed instead?
    fn ensure_sketches_built(&mut self) {
        let unbuilt_sketch_ids: Vec<SketchId> = self
            .sketches
            .values()
            .filter(|sketch| !sketch.is_built())
            .map(|sketch| *sketch.id())
            .collect();

        if unbuilt_sketch_ids.is_empty() {
            return;
        }

        let mut sketch_stores = self.take_sketch_stores();

        for sketch_id in unbuilt_sketch_ids {
            let store = sketch_stores
                .get_mut(&sketch_id)
                .expect("Unexpected: could not find sketch store");

            for plugin in Self::plugins() {
                plugin.build_sketch(&sketch_id, self, &ENGINE_STORE, store);
            }

            self.sketches
                .get_mut(&sketch_id)
                .expect("Unexpected: could not find sketch")
                .mark_built();
        }

        self.set_sketch_stores(sketch_stores);
    }

    pub(crate) fn manage_sketch(&mut self, sketch: Sketch) -> &Sketch {
        let id = *sketch.id();

        self.sketches.insert(id, sketch);

        self.sketches
            .get(&id)
            .expect("Unexpected: sketch not found")
    }

    pub(crate) fn take_sketch_stores(&mut self) -> HashMap<SketchId, SketchStore> {
        let mut sketch_stores = std::mem::take(&mut self.sketch_store_buffer);

        sketch_stores.extend(
            self.sketches_mut()
                .iter_mut()
                .map(|(sketch_id, sketch)| (*sketch_id, sketch.take_store())),
        );

        sketch_stores
    }

    pub(crate) fn set_sketch_stores(&mut self, mut sketch_stores: HashMap<SketchId, SketchStore>) {
        for (sketch_id, sketch_store) in sketch_stores.drain() {
            let sketch = self
                .sketches
                .get_mut(&sketch_id)
                .expect("Unexpected: could not find sketch");

            sketch.set_store(sketch_store);
        }

        self.sketch_store_buffer = sketch_stores;
    }

    pub fn sketches(&self) -> &IndexMap<SketchId, Sketch> {
        &self.sketches
    }

    pub fn sketches_mut(&mut self) -> &mut IndexMap<SketchId, Sketch> {
        &mut self.sketches
    }

    pub fn remove_sketch(&mut self, id: &SketchId) {
        self.sketches.shift_remove(id);
    }

    pub(crate) fn manage_render_texture(
        &mut self,
        render_texture: RenderTexture,
    ) -> &RenderTexture {
        let id = *render_texture.id();

        self.render_textures.entry(id).or_insert(render_texture)
    }

    pub fn render_textures(&self) -> &IndexMap<RenderTextureId, RenderTexture> {
        &self.render_textures
    }

    pub fn render_textures_mut(&mut self) -> &mut IndexMap<RenderTextureId, RenderTexture> {
        &mut self.render_textures
    }

    pub fn remove_render_texture(&mut self, id: &RenderTextureId) {
        self.render_textures.shift_remove(id);
    }

    pub fn manage_output_window(&mut self, output_window: OutputWindow) -> &OutputWindow {
        self.output_window_manager
            .manage_output_window(output_window)
    }

    pub fn output_windows(&self) -> &HashMap<OutputWindowId, OutputWindow> {
        self.output_window_manager.output_windows()
    }

    pub fn output_windows_mut(&mut self) -> &mut HashMap<OutputWindowId, OutputWindow> {
        self.output_window_manager.output_windows_mut()
    }

    pub fn output_window_id_for_window_id(&self, window_id: &WindowId) -> &OutputWindowId {
        self.output_window_manager
            .output_window_id_for_window_id(window_id)
    }

    pub fn remove_output_window(&mut self, id: &OutputWindowId) {
        self.output_window_manager.remove_output_window(id)
    }

    pub(crate) fn plugins() -> &'static Vec<LoadedPlugin> {
        PLUGINS_CELL
            .get()
            .expect("Unexpected: plugins cell not initialised yet")
    }

    pub(crate) fn plugin_extensions() -> Vec<Extension> {
        Self::plugins()
            .iter()
            .map(|plugin| plugin.extension())
            .collect()
    }

    pub fn store(&self) -> &'static Store {
        &ENGINE_STORE
    }

    pub fn wgpu_handle(&self) -> &Arc<WgpuHandle> {
        &self.wgpu_handle
    }

    pub fn typescript_declarations(&self) -> Option<String> {
        let declarations: Vec<String> = Self::plugins()
            .iter()
            .filter_map(|plugin| plugin.typescript_declaration())
            .collect();

        if declarations.is_empty() {
            return None;
        }

        Some(declarations.join("\n"))
    }
}
