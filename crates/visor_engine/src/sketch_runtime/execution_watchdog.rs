use std::{future::Future, time::Duration};

use anyhow::{Result, anyhow};
use deno_core::v8;
use tokio::{runtime::Handle, time::Instant};

const EXECUTION_TIMEOUT: Duration = Duration::from_secs(1);

pub(crate) struct ExecutionWatchdog {
    engine_runtime_handle: Handle,
    isolate_handle: v8::IsolateHandle,
}

impl ExecutionWatchdog {
    pub(crate) fn new(engine_runtime_handle: Handle, isolate_handle: v8::IsolateHandle) -> Self {
        Self {
            engine_runtime_handle,
            isolate_handle,
        }
    }

    pub(crate) fn execute<T>(
        &self,
        runtime_handle: &Handle,
        operation_name: &str,
        future: impl Future<Output = Result<T>>,
    ) -> Result<T> {
        let deadline = Instant::now() + EXECUTION_TIMEOUT;

        let isolate_handle = self.isolate_handle.clone();

        let watchdog_task = self.engine_runtime_handle.spawn(async move {
            tokio::time::sleep_until(deadline).await;

            isolate_handle.terminate_execution();
        });

        runtime_handle.block_on(async {
            let result = tokio::time::timeout_at(deadline, future).await;

            watchdog_task.abort();

            let watchdog_timed_out = match watchdog_task.await {
                Ok(()) => true,
                Err(error) if error.is_cancelled() => false,
                Err(error) => return Err(error.into()),
            };

            if watchdog_timed_out {
                self.isolate_handle.cancel_terminate_execution();
            }

            match result {
                Ok(result) if !watchdog_timed_out => result,
                _ => Err(anyhow!(
                    "Sketch {operation_name} ran for longer than {} second and timed out",
                    EXECUTION_TIMEOUT.as_secs()
                )),
            }
        })
    }
}
