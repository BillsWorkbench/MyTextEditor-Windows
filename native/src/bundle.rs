//! The distributed executable carries its own pinned runtime. Windows requires
//! real files for LoadLibraryExW, so materialize them in the user's app cache.
use crate::files::{self, Res};
use std::{
    fs,
    io::Read,
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};
use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;

const FILES: &[(&str, &[u8])] = &[
    (
        "Scintilla.dll",
        include_bytes!("../target/release/Scintilla.dll"),
    ),
    (
        "Lexilla.dll",
        include_bytes!("../target/release/Lexilla.dll"),
    ),
    (
        "scintilla-license.txt",
        include_bytes!("../scintilla-license.txt"),
    ),
    (
        "lexilla-license.txt",
        include_bytes!("../lexilla-license.txt"),
    ),
    (
        "THIRD-PARTY.txt",
        include_bytes!("../target/dist/THIRD-PARTY.txt"),
    ),
];

pub struct Runtime {
    pub dir: PathBuf,
    // Deny writes and deletion between verification and LoadLibraryExW.
    _verified: Vec<fs::File>,
}

pub(crate) fn verified(path: &Path, data: &[u8]) -> std::io::Result<fs::File> {
    let mut f = fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(path)?;
    if f.metadata()?.len() != data.len() as u64 {
        return Err(std::io::Error::other("Unexpected file size"));
    }
    let mut buf = vec![0; 128 * 1024];
    for chunk in data.chunks(buf.len()) {
        f.read_exact(&mut buf[..chunk.len()])?;
        if &buf[..chunk.len()] != chunk {
            return Err(std::io::Error::other("File verification failed"));
        }
    }
    Ok(f)
}
fn ensure(path: &Path, data: &[u8]) -> Res<fs::File> {
    if let Ok(f) = verified(path, data) {
        return Ok(f);
    }
    // Publish complete files atomically. A concurrent launch may finish first.
    let result = files::atomic(path, data, None, None);
    verified(path, data).map_err(|e| {
        format!(
            "Could not prepare {}.\n\n{}",
            path.display(),
            result.err().unwrap_or_else(|| e.to_string())
        )
    })
}
fn materialize(dir: PathBuf) -> Res<Runtime> {
    fs::create_dir_all(&dir).map_err(|e| format!("Could not create {}.\n\n{e}", dir.display()))?;
    let mut handles = Vec::with_capacity(FILES.len());
    for &(name, data) in FILES {
        handles.push(ensure(&dir.join(name), data)?);
    }
    Ok(Runtime {
        dir,
        _verified: handles,
    })
}
pub fn prepare() -> Res<Runtime> {
    #[cfg(test)]
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-profile");
    #[cfg(not(test))]
    let base = files::runtime_dir();
    materialize(base.join("runtime").join(env!("CARGO_PKG_VERSION")))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cold_start_reuse_and_repair() {
        let dir = std::env::temp_dir().join(format!(
            "mte-bundle-{}-{}",
            std::process::id(),
            files::now()
        ));
        let first = materialize(dir.clone()).unwrap();
        let second = materialize(dir.clone()).unwrap();
        drop((first, second));
        fs::remove_file(dir.join("Lexilla.dll")).unwrap();
        fs::write(dir.join("Scintilla.dll"), b"damaged").unwrap();
        drop(materialize(dir.clone()).unwrap());
        for &(name, data) in FILES {
            assert!(verified(&dir.join(name), data).is_ok());
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
