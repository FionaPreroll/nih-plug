//! A plugin for the wrappers' tests: its editor keeps the [`AsyncExecutor`] it was given, as an
//! editor that starts background tasks does, and it notes on its thread when it is dropped.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::error::Error;
use std::sync::Arc;

use nice_plug_core::context::gui::GuiContext;
use nice_plug_core::editor::dpi::NativeSize;
use nice_plug_core::editor::{HostMethods, SpawnedEditor};

use crate::prelude::*;

thread_local! {
    /// Whether a [`KeepsExecutor`] was dropped on this thread.
    pub static DROPPED: Cell<bool> = const { Cell::new(false) };
}

struct NoParams;

unsafe impl Params for NoParams {
    fn param_map(&self) -> Vec<(String, ParamPtr, String)> {
        Vec::new()
    }

    fn serialize_fields(&self) -> BTreeMap<String, String> {
        BTreeMap::new()
    }
}

#[derive(Default)]
pub struct KeepsExecutor;

impl Drop for KeepsExecutor {
    fn drop(&mut self) {
        DROPPED.with(|dropped| dropped.set(true));
    }
}

pub struct ExecutorEditor {
    _executor: AsyncExecutor<KeepsExecutor>,
}

impl Editor for ExecutorEditor {
    type Handle = ();

    fn spawn(
        &self,
        _parent: Option<ParentWindowHandle>,
        _wait_for_parent: bool,
        _fallback_scale_factor: Option<f64>,
        _gui_context: GuiContext,
        _host: Option<HostMethods>,
    ) -> Result<SpawnedEditor<Self::Handle>, Box<dyn Error>> {
        Err(String::from("The test plugin opens no window").into())
    }

    fn size(&self) -> NativeSize<u32> {
        NativeSize {
            width: 0,
            height: 0,
        }
    }
}

impl Plugin for KeepsExecutor {
    const NAME: &'static str = "Keeps Executor";
    const VENDOR: &'static str = "nice-plug";
    const URL: &'static str = "https://codeberg.org/RustAudio/nice-plug";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = "0.0.0";
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[];

    type Editor = ExecutorEditor;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        Arc::new(NoParams)
    }

    fn editor(&mut self, async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        Some(ExecutorEditor {
            _executor: async_executor,
        })
    }

    fn process(
        &mut self,
        _buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        ProcessStatus::Normal
    }
}

impl ClapPlugin for KeepsExecutor {
    const CLAP_ID: &'static str = "org.rustaudio.nice-plug.keeps-executor";
    const CLAP_DESCRIPTION: Option<&'static str> = None;
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[];
}
