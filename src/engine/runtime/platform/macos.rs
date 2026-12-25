//! macOS worker path: AppKit refuses to create its window anywhere but the
//! main thread, so the worker cannot start the desktop adapter.  The CLI
//! drives the adapter directly with `lwe-cli -m mac` instead.
//!
//! TODO: hand the adapter off to the main thread (and give `mac_app` a
//! `run` with a command loop) so the GUI works on macOS too.

use std::sync::mpsc::Receiver;

use crate::engine::runtime::EngineCommand;
use crate::scene::adapters::AdapterConfig;
use crate::scene::error::EngineError;

/// Reports that the desktop adapter has to run on the main thread.
pub fn run(_adapter: AdapterConfig, _commands: Receiver<EngineCommand>) -> Result<(), EngineError> {
    Err(EngineError::Failed(
        "the macOS adapter has to run on the main thread: use `lwe-cli -m mac`",
    ))
}
