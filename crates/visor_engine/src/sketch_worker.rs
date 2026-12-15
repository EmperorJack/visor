use std::path::PathBuf;

use anyhow::Result;
use tokio::{
    runtime::Handle,
    sync::{mpsc, oneshot},
};

use crate::{
    engine::Engine,
    sketch::SketchId,
    sketch_runtime::runtime::{RuntimeExecuteFunctionResult, SketchRuntime},
    sketch_store::SketchStore,
    store::ENGINE_STORE,
};

#[derive(Debug)]
pub(crate) struct SketchUpdateResult {
    pub id: SketchId,
    pub store: SketchStore,
    pub compile_error: Option<String>,
    pub runtime_error: Option<String>,
}

pub(crate) enum SketchWorkerTask {
    RequestCompile(PathBuf, oneshot::Sender<()>),
    RequestSetup(oneshot::Sender<()>),
    Update(SketchStore, oneshot::Sender<SketchUpdateResult>),
}

pub(crate) struct SketchWorker {
    id: SketchId,
    file_path: PathBuf,
    task_receiver: mpsc::Receiver<SketchWorkerTask>,
    tokio_runtime: tokio::runtime::Runtime,
    engine_runtime_handle: Handle,
    runtime: Option<SketchRuntime>,
    request_compile: bool,
    request_setup: bool,
    compile_error: Option<String>,
    runtime_error: Option<String>,
}

impl SketchWorker {
    pub(crate) fn new(
        id: SketchId,
        file_path: PathBuf,
        task_receiver: mpsc::Receiver<SketchWorkerTask>,
        engine_runtime_handle: Handle,
    ) -> Self {
        let tokio_runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("Unexpected: could not create tokio runtime for sketch worker");

        Self {
            id,
            file_path,
            task_receiver,
            tokio_runtime,
            engine_runtime_handle,
            runtime: None,
            request_compile: true,
            request_setup: true,
            compile_error: None,
            runtime_error: None,
        }
    }

    pub(crate) fn run(&mut self) {
        while let Some(task) = self.task_receiver.blocking_recv() {
            match task {
                SketchWorkerTask::RequestCompile(file_path, result_sender) => {
                    self.file_path = file_path;
                    self.request_compile = true;

                    result_sender
                        .send(())
                        .expect("Unexpected: could not send request compile result back to sketch");
                }

                SketchWorkerTask::RequestSetup(result_sender) => {
                    self.request_setup = true;

                    result_sender
                        .send(())
                        .expect("Unexpected: could not send request setup result back to sketch");
                }

                SketchWorkerTask::Update(store, result_sender) => {
                    let store = self.update(store);

                    result_sender
                        .send(SketchUpdateResult {
                            id: self.id,
                            store,
                            compile_error: self.compile_error.clone(),
                            runtime_error: self.runtime_error.clone(),
                        })
                        .expect("Unexpected: could not send update result back to sketch");
                }
            }
        }
    }

    fn update(&mut self, mut store: SketchStore) -> SketchStore {
        store.set_file_path(&self.file_path);

        if self.request_compile {
            // Drop the current runtime if there is one
            self.runtime = None;

            let mut runtime = SketchRuntime::new(
                self.tokio_runtime.handle().clone(),
                self.engine_runtime_handle.clone(),
                Engine::plugin_extensions(),
            );

            for plugin in Engine::plugins() {
                plugin.before_sketch_update(&self.id, &ENGINE_STORE, &mut store);
            }

            runtime.put_state(store);

            let compile_error = runtime
                .compile(&self.file_path)
                .expect("Unexpected: could not compile sketch into runtime");

            store = runtime.take_state();

            self.runtime = Some(runtime);

            self.compile_error = compile_error.map(|error| error.to_string());

            self.request_compile = false;
        } else if self.runtime.is_some() {
            for plugin in Engine::plugins() {
                plugin.before_sketch_update(&self.id, &ENGINE_STORE, &mut store);
            }
        }

        if let Some(runtime) = &mut self.runtime {
            if self.compile_error.is_none() {
                runtime.put_state(store);

                let execute_result = Self::execute_sketch_lifecycle(self.request_setup, runtime);

                store = runtime.take_state();

                self.request_setup = false;

                self.runtime_error = execute_result.err().map(|error| error.to_string());
            }

            for plugin in Engine::plugins() {
                plugin.after_sketch_update(&self.id, &ENGINE_STORE, &mut store);
            }
        }

        store
    }

    fn execute_sketch_lifecycle(request_setup: bool, runtime: &mut SketchRuntime) -> Result<()> {
        if request_setup {
            // TODO: setup errors are being overridden by next successful update, setup should be fallible like compile
            // Might mean we need a teardown function too? E.g: connect/disconnect midi input device
            if let RuntimeExecuteFunctionResult::Error(error) = runtime.execute_function("setup") {
                return Err(error);
            }
        }

        if let RuntimeExecuteFunctionResult::Error(error) = runtime.execute_function("update") {
            return Err(error);
        }

        Ok(())
    }
}
