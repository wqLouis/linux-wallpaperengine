//! Linux worker path: the Wayland layer-shell adapter runs on the worker
//! thread and owns the connection, the surface and the graphics app.

use std::sync::mpsc::Receiver;

use crate::engine::runtime::EngineCommand;
use crate::scene::adapters::{AdapterConfig, wlr_app};
use crate::scene::error::EngineError;

/// Runs the wallpaper on the worker thread with the Wayland adapter.
pub fn run(adapter: AdapterConfig, commands: Receiver<EngineCommand>) -> Result<(), EngineError> {
    wlr_app::run(adapter, Some(commands))
}
