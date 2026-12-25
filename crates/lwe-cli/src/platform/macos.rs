//! macOS display modes: `mac` (AppKit desktop window), `winit`, `gnome`.
//!
//! The Wayland layer-shell adapter is Linux-only; asking for `wlr` on macOS
//! says so instead of failing to reach an adapter that is not built.

use linux_wallpaper_engine::scene::adapters::{AdapterConfig, gnome_app, mac_app, winit_adapter};
use linux_wallpaper_engine::scene::error::EngineError;

/// Runs the adapter selected by `mode`.
pub fn run_adapter(mode: &str, config: AdapterConfig) -> Result<(), EngineError> {
    match mode {
        "winit" => winit_adapter::start(config),
        "wlr" => {
            eprintln!("The 'wlr' display mode is not available on macOS; use -m mac");
            std::process::exit(1);
        }
        "gnome" => gnome_app::start(config),
        "mac" => mac_app::start(config),
        _ => {
            eprintln!(
                "Unknown display mode '{}'. Valid: wlr, winit, gnome, mac",
                mode
            );
            std::process::exit(1);
        }
    }
}
