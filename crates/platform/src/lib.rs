//! Operating-system integration boundary. Windows APIs live behind this crate.

#[derive(Debug, Clone, Copy)]
pub enum PlatformCapability { NativeWindow, DesktopHost, FileDrop, ShellOpen, Composition }

pub fn platform_name() -> &'static str {
    if cfg!(windows) { "Windows" } else { "Development host" }
}

#[cfg(windows)]
pub mod windows_shell {
    use std::path::Path;
    use std::process::Command;

    /// Opens a file or folder with its registered Windows application.
    pub fn open_path(path: &Path) -> std::io::Result<()> {
        Command::new("explorer.exe").arg(path).spawn().map(|_| ())
    }
}

#[cfg(not(windows))]
pub mod windows_shell {
    use std::path::Path;
    pub fn open_path(_path: &Path) -> std::io::Result<()> {
        Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "MO Fence desktop integration is Windows-only"))
    }
}
