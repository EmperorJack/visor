use std::{
    path::PathBuf,
    sync::{Arc, mpsc},
};

use anyhow::{Result, bail};
use clap::Parser;
use notify::{RecommendedWatcher, Watcher};
use tao::{
    event::{Event, WindowEvent},
    window::WindowBuilder,
};
use visor_core::{
    EngineBuilder, OutputWindowBuilder, RenderTextureBuilder, SketchBuilder, core_plugins,
};

#[derive(Parser)]
pub(crate) struct RunArgs {
    #[arg(help = "Path to a Visor sketch file e.g: ~/visor/sketch.ts")]
    sketch_file_path: PathBuf,

    #[arg(help = "Output window width in pixels")]
    width: Option<u32>,

    #[arg(help = "Output window height in pixels")]
    height: Option<u32>,

    #[arg(
        short,
        long,
        help = "Watch the sketch file and hot reload when it changes"
    )]
    watch: bool,
}

pub(crate) fn run_sketch(args: RunArgs, plugins: Option<Vec<PathBuf>>) -> Result<()> {
    let watcher_state = if args.watch {
        let (watcher_event_sender, watcher_event_receiver) =
            mpsc::channel::<Result<notify::Event, notify::Error>>();

        let mut watcher = RecommendedWatcher::new(
            move |event_result| {
                watcher_event_sender
                    .send(event_result)
                    .expect("Unexpected: could not send watch event to channel");
            },
            notify::Config::default(),
        )
        .expect("Unexpected: could not setup file watcher");

        watcher
            .watch(&args.sketch_file_path, notify::RecursiveMode::NonRecursive)
            .expect("Unexpected: could not watch sketch file path");

        Some((watcher, watcher_event_receiver))
    } else {
        None
    };

    let event_loop = tao::event_loop::EventLoop::new();

    let mut engine_builder = EngineBuilder::default().with_plugins(core_plugins());

    if let Some(plugins) = plugins {
        engine_builder = engine_builder.with_linked_plugins(plugins)
    }

    let width = args.width.unwrap_or(600);
    let height = args.height.unwrap_or(400);

    if width == 0 || height == 0 {
        bail!("Sketch dimensions must be greater than zero");
    }

    let mut engine = engine_builder.build();

    if !args.sketch_file_path.exists() {
        bail!(
            "Failed to find sketch file for path: {}",
            args.sketch_file_path.display()
        );
    }

    let sketch_id = *SketchBuilder::new(args.sketch_file_path)
        .build(&mut engine)
        .id();

    let render_texture = RenderTextureBuilder::new(width, height)
        .with_sample_count(4)
        .build(&mut engine);
    let render_texture_id = *render_texture.id();
    let render_texture_view = render_texture.texture_view().clone();

    let sketch = engine
        .sketches_mut()
        .get_mut(&sketch_id)
        .expect("Unexpected: could not find sketch");

    sketch.set_size(width, height);
    sketch.set_target_render_texture_id(Some(&render_texture_id));

    let window = WindowBuilder::new()
        .with_title("Output Window")
        .with_inner_size(tao::dpi::PhysicalSize::new(width, height))
        .build(&event_loop)
        .expect("Unexpected: could not build output window");

    let output_window_id = *OutputWindowBuilder::new(Arc::new(window))
        .build(&mut engine)?
        .id();

    engine
        .output_windows_mut()
        .get_mut(&output_window_id)
        .expect("Unexpected: could not find output window")
        .set_source_texture(Some(&render_texture_view));

    let mut just_recompiled = true;

    event_loop.run(move |event, _event_loop, control_flow| {
        *control_flow = tao::event_loop::ControlFlow::Poll;

        if let Some((_, watcher_receiver)) = &watcher_state {
            let mut sketch_file_updated = false;

            while let Ok(event_result) = watcher_receiver.try_recv() {
                let event = event_result.expect("Unexpected: watcher event error");

                match event.kind {
                    notify::EventKind::Create(_)
                    | notify::EventKind::Modify(_)
                    | notify::EventKind::Remove(_) => {
                        sketch_file_updated = true;
                    }
                    _ => {}
                }
            }

            if sketch_file_updated {
                log::info!("Recompiling sketch...");

                // TODO: should calling recompile actually do the compile?
                // The issue is it might actually draw, if code is outside the lifecycle functions, maybe that is fine?
                engine
                    .sketches()
                    .get(&sketch_id)
                    .expect("Unexpected: could not find sketch")
                    .request_compile();

                just_recompiled = true;
            }
        }

        match event {
            Event::WindowEvent {
                window_id, event, ..
            } => match event {
                WindowEvent::CloseRequested => {
                    let output_window_id = *engine.output_window_id_for_window_id(&window_id);

                    engine.remove_output_window(&output_window_id);
                }

                WindowEvent::Destroyed => {
                    if engine.output_windows().is_empty() {
                        std::process::exit(0)
                    }
                }

                WindowEvent::Resized(size) => {
                    if size.width == 0 || size.height == 0 {
                        return;
                    }

                    let output_window_id = *engine.output_window_id_for_window_id(&window_id);

                    engine
                        .sketches_mut()
                        .get_mut(&sketch_id)
                        .expect("Unexpected: could not find sketch")
                        .set_size(size.width, size.height);

                    let render_texture = engine
                        .render_textures_mut()
                        .get_mut(&render_texture_id)
                        .expect("Unexpected: could not find render texture");

                    render_texture.resize(size.width, size.height);

                    let render_texture_view = render_texture.texture_view().clone();

                    let output_window = engine
                        .output_windows_mut()
                        .get_mut(&output_window_id)
                        .unwrap_or_else(|| {
                            panic!(
                                "Unexpected: could not find output window with id {}",
                                output_window_id.0
                            )
                        });

                    output_window.resize_surface(size);

                    output_window.set_source_texture(Some(&render_texture_view));
                }
                _ => {}
            },

            Event::MainEventsCleared => {
                engine.update();

                let sketch = engine
                    .sketches()
                    .get(&sketch_id)
                    .expect("Unexpected: could not find sketch");

                if just_recompiled {
                    if let Some(error) = sketch.compile_error() {
                        log::error!("{}", error);
                    } else {
                        log::info!("Sketch compiled successfully!");
                    }

                    just_recompiled = false;
                }

                let logs = visor_plugin_log::LogPlugin::get_state(sketch.sketch_store());

                for log in logs {
                    match log.message_type {
                        visor_plugin_log::LogEntryType::Stdout => {
                            log::info!("{}", log.message)
                        }
                        visor_plugin_log::LogEntryType::Stderr => {
                            log::error!("{}", log.message)
                        }
                    };
                }

                if let Some(error) = sketch.runtime_error() {
                    log::error!("{}", error);
                }
            }
            _ => (),
        }
    });
}
