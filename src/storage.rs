//! Writes files in a way that keeps the old content intact if the app crashes.

use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::{fs, io, process};

/// How a file is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Durability {
    /// The permissions of an existing file are kept.
    Plain,
    /// Only the owner can read it.
    Private,
    /// Like `Private`, and the write waits until the data is on disk, because
    /// it can't be loaded again.
    Persistent,
}

/// Convert `text` to a file name. Path separators and characters that Windows
/// doesn't allow become underscores.
pub fn file_name(text: &str) -> String {
    text.replace(['/', '\\', ':', '<', '>', '"', '|', '?', '*'], "_")
}

/// Write to a temporary file in the same folder, then rename it to `path`.
pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    replace(path, bytes, Durability::Plain)
}

/// Write a file that only its owner can read.
pub fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    replace(path, bytes, Durability::Private)
}

/// Write a file that only its owner can read, and wait until it is on disk.
pub fn persist(path: &Path, bytes: &[u8]) -> io::Result<()> {
    replace(path, bytes, Durability::Persistent)
}

/// Set the permissions of a file so that only its owner can read it. Does
/// nothing on systems without Unix permissions.
pub fn make_private(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        const OWNER: u32 = 0o600;

        if fs::metadata(path)?.permissions().mode() & 0o777 != OWNER {
            fs::set_permissions(path, fs::Permissions::from_mode(OWNER))?;
        }
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

fn replace(path: &Path, bytes: &[u8], durability: Durability) -> io::Result<()> {
    // The same file can be written twice at the same time, so each temporary
    // file has its own name.
    static NEXT: AtomicU64 = AtomicU64::new(0);

    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    let temporary = path.with_added_extension(format!("{}-{number}.new", process::id()));
    let old = fs::metadata(path)
        .ok()
        .filter(|_| durability == Durability::Plain);
    write_new(&temporary, bytes, durability)
        .and_then(|()| match old {
            Some(old) => fs::set_permissions(&temporary, old.permissions()),
            None => Ok(()),
        })
        .and_then(|()| fs::rename(&temporary, path))
        .inspect_err(|_| {
            let _ = fs::remove_file(&temporary);
        })
}

/// Create a file and write its content.
fn write_new(path: &Path, bytes: &[u8], durability: Durability) -> io::Result<()> {
    let is_private = durability != Durability::Plain;
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    if is_private {
        use std::os::unix::fs::OpenOptionsExt;

        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    if is_private {
        make_private(path)?;
    }
    file.write_all(bytes)?;
    if durability == Durability::Persistent {
        file.sync_all()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_name_has_only_what_every_system_allows() {
        let name = file_name(r#"a/b\c:d<e>f"g|h?i*j k.png"#);
        assert_eq!(name, "a_b_c_d_e_f_g_h_i_j k.png");
    }
}
