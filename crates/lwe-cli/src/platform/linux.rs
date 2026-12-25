//! Linux display modes: `wlr` (Wayland layer shell), `winit`, `gnome`.

use linux_wallpaper_engine::scene::adapters::{AdapterConfig, gnome_app, winit_adapter, wlr_app};
use linux_wallpaper_engine::scene::error::EngineError;

/// Runs the adapter selected by `mode`.
pub fn run_adapter(mode: &str, config: AdapterConfig) -> Result<(), EngineError> {
    match mode {
        "winit" => winit_adapter::start(config),
        "wlr" => wlr_app::start(config),
        "gnome" => gnome_app::start(config),
        "mac" => {
            eprintln!("The 'mac' display mode is only available on macOS");
            Ok(())
        }
        _ => {
            eprintln!(
                "Unknown display mode '{}'. Valid: wlr, winit, gnome, mac",
                mode
            );
            std::process::exit(1);
        }
    }
}
