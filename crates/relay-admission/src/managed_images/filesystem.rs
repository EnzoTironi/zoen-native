use super::AnchorError;
use std::fs::{self, File, OpenOptions};
use std::path::Path;

pub(super) fn unavailable(_: std::io::Error) -> AnchorError {
    AnchorError::Unavailable
}
pub(super) fn regular(path: &Path) -> Result<(), AnchorError> {
    let metadata = fs::symlink_metadata(path).map_err(unavailable)?;
    if !metadata.is_file() {
        return Err(AnchorError::Invalid);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o077 != 0 {
            return Err(AnchorError::Invalid);
        }
    }
    Ok(())
}
pub(super) fn lock_file(directory: &Path, name: &str) -> Result<File, AnchorError> {
    let path = directory.join(name);
    regular(&path)?;
    OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .map_err(unavailable)
}
pub(super) fn options() -> OpenOptions {
    let mut options = OpenOptions::new();
    options.write(true).read(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
}
pub(super) fn sync_directory(path: &Path) -> Result<(), AnchorError> {
    // Do not claim crash durability on platforms lacking directory fsync.
    #[cfg(unix)]
    {
        File::open(path)
            .and_then(|file| file.sync_all())
            .map_err(unavailable)
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        Err(AnchorError::Unavailable)
    }
}
