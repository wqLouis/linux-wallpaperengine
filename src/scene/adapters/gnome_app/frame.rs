//! Shared frame hand-off between the renderer and the GNOME Shell extension.
//!
//! The rendered frame is written into a file inside a tmpfs (/dev/shm) and
//! only its path is sent over D-Bus.  Two files are used alternately, so the
//! extension can read a complete frame while the next one is rendered.

use std::fs::{File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

use memmap2::MmapMut;

/// A memory-mapped shared file holding one frame.
struct FrameFile {
    path: PathBuf,
    path_str: String,
    file: File,
    mmap: Option<MmapMut>,
    mapped_len: usize,
}

/// Manages double-buffered memory-mapped shared frame files.
pub struct FrameWriter {
    files: Vec<FrameFile>,
    next: usize,
}

impl FrameWriter {
    /// Create the shared frame files.
    ///
    /// `tag` is used to make the file names unique per process, so several
    /// instances of the app can run at the same time.
    pub fn new(tag: &str) -> io::Result<Self> {
        let dir = shared_dir();
        let mut files = Vec::new();

        for index in 0..2 {
            let path = dir.join(format!("lwe-frame-{}-{index}.rgba", tag));
            let path_str = path.to_string_lossy().into_owned();
            let file = OpenOptions::new()
                .create(true)
                .read(true)
                .write(true)
                .truncate(true)
                .open(&path)?;
            files.push(FrameFile {
                path,
                path_str,
                file,
                mmap: None,
                mapped_len: 0,
            });
        }

        Ok(Self { files, next: 0 })
    }

    /// Return a mutable slice directly backed by the next `/dev/shm` file
    /// together with its cached path string.
    ///
    /// The file is only resized and re-mapped on first use or resolution
    /// change, eliminating per-frame intermediate buffers and write syscalls.
    pub fn next_slot(&mut self, len: usize) -> io::Result<(&mut [u8], &str)> {
        let index = self.next;
        self.next = (self.next + 1) % self.files.len();

        let frame = &mut self.files[index];
        if frame.mmap.is_none() || frame.mapped_len != len {
            frame.mmap = None;
            frame.file.set_len(len as u64)?;
            let mmap = unsafe { MmapMut::map_mut(&frame.file)? };
            frame.mmap = Some(mmap);
            frame.mapped_len = len;
        }
        let slice = frame.mmap.as_mut().expect("mmap initialized");
        Ok((slice, &frame.path_str))
    }
}

impl Drop for FrameWriter {
    fn drop(&mut self) {
        for frame in &self.files {
            let _ = std::fs::remove_file(&frame.path);
        }
    }
}

/// The directory used for the shared frames.
///
/// /dev/shm is preferred because it is a tmpfs: the frames never reach the
/// disk.  When it is not available the temporary directory is used instead.
fn shared_dir() -> PathBuf {
    let shm = Path::new("/dev/shm");
    if shm.is_dir() {
        shm.to_path_buf()
    } else {
        std::env::temp_dir()
    }
}
