//! Adapter dispatch of the CLI.
//!
//! The display adapters are platform-specific: the Wayland layer-shell
//! adapter only exists on Linux, the AppKit adapter only on macOS.  Each
//! platform owns its display-mode match here, so the shared command line
//! code stays free of platform conditionals.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;

#[cfg(target_os = "linux")]
pub use linux::run_adapter;
#[cfg(target_os = "macos")]
pub use macos::run_adapter;
