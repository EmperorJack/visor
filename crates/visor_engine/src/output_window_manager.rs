use std::collections::HashMap;

use tao::window::WindowId;

use crate::output_window::{OutputWindow, OutputWindowId};

pub(crate) struct OutputWindowManager {
    output_windows: HashMap<OutputWindowId, OutputWindow>,
    output_window_ids_by_window_id: HashMap<WindowId, OutputWindowId>,
}

impl OutputWindowManager {
    pub(crate) fn new() -> Self {
        Self {
            output_windows: HashMap::new(),
            output_window_ids_by_window_id: HashMap::new(),
        }
    }

    pub(crate) fn output_windows(&self) -> &HashMap<OutputWindowId, OutputWindow> {
        &self.output_windows
    }

    pub(crate) fn output_windows_mut(&mut self) -> &mut HashMap<OutputWindowId, OutputWindow> {
        &mut self.output_windows
    }

    pub(crate) fn output_window_id_for_window_id(&self, window_id: &WindowId) -> &OutputWindowId {
        self.output_window_ids_by_window_id
            .get(window_id)
            .unwrap_or_else(|| {
                panic!(
                    "Unexpected: could not find output window id for native window with id {:?}",
                    window_id
                )
            })
    }

    pub(crate) fn manage_output_window(&mut self, output_window: OutputWindow) -> &OutputWindow {
        let output_window_id = *output_window.id();
        // TODO: should the output window id just be the native window id?
        let window_id = output_window.window().id();

        self.output_window_ids_by_window_id
            .insert(window_id, output_window_id);
        self.output_windows
            .entry(output_window_id)
            .or_insert(output_window)
    }

    pub(crate) fn remove_output_window(&mut self, id: &OutputWindowId) {
        self.output_window_ids_by_window_id
            .retain(|_, output_window_id| output_window_id != id);
        self.output_windows.remove(id);
    }

    pub(crate) fn present(&mut self) {
        self.output_windows.values_mut().for_each(|output_window| {
            output_window.present();
        });
    }
}
