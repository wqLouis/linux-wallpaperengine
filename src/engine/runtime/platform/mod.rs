//! Platform-specific render loop for the wallpaper worker.
//!
//! The worker thread never touches AppKit: on macOS the desktop adapter is
//! started from the process main thread by the CLI, so the worker reports
//! that limitation instead.  Each platform keeps its own path here, which
//! leaves the shared runtime code free of platform conditionals.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;

#[cfg(target_os = "linux")]
pub use linux::run;
#[cfg(target_os = "macos")]
pub use macos::run;
