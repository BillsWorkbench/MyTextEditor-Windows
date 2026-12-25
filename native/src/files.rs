use super::*;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    os::windows::fs::MetadataExt,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};
use windows_sys::Win32::Storage::FileSystem::{MOVEFILE_WRITE_THROUGH, MoveFileExW, ReplaceFileW};
pub type Res<T> = Result<T, String>;
pub const UTF8: &str = "UTF-8";
pub const FORMATS: [&str; 7] = [
    UTF8,
    "UTF-8 BOM",
    "UTF-16 LE",
    "UTF-16 BE",
    "UTF-32 LE",
    "UTF-32 BE",
    "Windows-1252",
];
pub fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
pub fn decode(data: &[u8]) -> Res<(String, &'static str)> {
    let invalid = "Invalid text encoding";
    let (text, id) = match data {
        [255, 254, 0, 0, rest @ ..] | [0, 0, 254, 255, rest @ ..] => {
            if rest.len() % 4 != 0 {
                return Err(invalid.into());
            }
            let le = data[0] == 255;
            let text = rest
                .chunks_exact(4)
                .map(|c| {
                    let n = c.try_into().unwrap();
                    char::from_u32(if le {
                        u32::from_le_bytes(n)
                    } else {
                        u32::from_be_bytes(n)
                    })
                    .ok_or(invalid)
                })
                .collect::<Result<String, _>>()?;
            (text, if le { 4 } else { 5 })
        }
        [255, 254, rest @ ..] | [254, 255, rest @ ..] => {
            if rest.len() % 2 != 0 {
                return Err(invalid.into());
            }
            let le = data[0] == 255;
            let words: Vec<_> = rest
                .chunks_exact(2)
                .map(|c| {
                    if le {
                        u16::from_le_bytes([c[0], c[1]])
                    } else {
                        u16::from_be_bytes([c[0], c[1]])
                    }
                })
                .collect();
            (
                String::from_utf16(&words).map_err(|_| invalid)?,
                if le { 2 } else { 3 },
            )
        }
        [239, 187, 191, rest @ ..] => (std::str::from_utf8(rest).map_err(|_| invalid)?.into(), 1),
        _ => match std::str::from_utf8(data) {
            Ok(s) => (s.into(), 0),
            Err(_) => (
                encoding_rs::WINDOWS_1252
                    .decode_without_bom_handling(data)
                    .0
                    .into_owned(),
                6,
            ),
        },
    };
    validate_text(&text)?;
    if id == 6 && encode(&text, FORMATS[id])? != data {
        return Err(invalid.into());
    }
    Ok((text, FORMATS[id]))
}
fn validate_text(text: &str) -> Res<()> {
    if text
        .bytes()
        .any(|c| c < b' ' && !matches!(c, b'\t' | b'\r' | b'\n' | b'\x0c'))
    {
        return Err("Binary data or unsupported control characters".into());
    }
    Ok(())
}
pub fn encode(text: &str, encoding: &str) -> Res<Vec<u8>> {
    Ok(match encoding {
        UTF8 => text.as_bytes().to_vec(),
        "UTF-8 BOM" => [b"\xef\xbb\xbf".as_slice(), text.as_bytes()].concat(),
        "UTF-16 LE" | "UTF-16 BE" => std::iter::once(0xfeffu16)
            .chain(text.encode_utf16())
            .flat_map(|x| {
                if encoding.ends_with("LE") {
                    x.to_le_bytes()
                } else {
                    x.to_be_bytes()
                }
            })
            .collect(),
        "UTF-32 LE" | "UTF-32 BE" => std::iter::once(0xfeffu32)
            .chain(text.chars().map(|c| c as u32))
            .flat_map(|x| {
                if encoding.ends_with("LE") {
                    x.to_le_bytes()
                } else {
                    x.to_be_bytes()
                }
            })
            .collect(),
        "Windows-1252" => {
            let (bytes, _, errors) = encoding_rs::WINDOWS_1252.encode(text);
            if errors {
                return Err("Some characters cannot be saved in Windows-1252. Choose UTF-8 in Format first.".into());
            }
            bytes.into_owned()
        }
        _ => return Err("Unknown encoding".into()),
    })
}
// Adopt the read buffer for ordinary UTF-8 files instead of copying it.
pub fn decode_owned(bytes: Vec<u8>) -> Res<(String, &'static str)> {
    if bytes.starts_with(b"\xef\xbb\xbf")
        || bytes.starts_with(&[0, 0, 254, 255])
        || bytes.starts_with(&[255, 254])
        || bytes.starts_with(&[254, 255])
    {
        return decode(&bytes);
    }
    match String::from_utf8(bytes) {
        Ok(text) => {
            validate_text(&text)?;
            Ok((text, UTF8))
        }
        Err(e) => decode(e.as_bytes()),
    }
}
pub fn read(path: &Path) -> Res<(String, &'static str, String)> {
    let bytes = fs::read(path).map_err(|e| format!("{}\n{e}", path.display()))?;
    let hash = digest(&bytes);
    let (text, enc) = decode_owned(bytes)?;
    Ok((text, enc, hash))
}
pub fn remote(p: &Path) -> bool {
    use std::path::{Component, Prefix};
    match p.components().next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::UNC(..) | Prefix::VerbatimUNC(..) => true,
            Prefix::Disk(d) | Prefix::VerbatimDisk(d) => {
                let root = [d as u16, 58, 92, 0];
                matches!(
                    unsafe {
                        windows_sys::Win32::Storage::FileSystem::GetDriveTypeW(root.as_ptr())
                    },
                    1 | 4
                )
            }
            _ => false,
        },
        _ => false,
    }
}
pub fn same(a: &Path, b: &Path) -> bool {
    if a == b || key(a) == key(b) {
        return true;
    }
    if remote(a) || remote(b) {
        return false;
    }
    let key = |p: &Path| {
        fs::canonicalize(p)
            .unwrap_or_else(|_| p.to_owned())
            .to_string_lossy()
            .to_lowercase()
    };
    a == b || key(a) == key(b)
}
// Only cache identities for opening tabs. Save/replace still rechecks disk paths.
pub fn identity(p: &Path) -> String {
    if !remote(p) {
        if let Ok(actual) = fs::canonicalize(p) {
            return key(&actual);
        }
    }
    key(p)
}
pub fn key(p: &Path) -> String {
    p.to_string_lossy().to_lowercase()
}
pub fn atomic(path: &Path, bytes: &[u8], expected: Option<&str>, backup: Option<&Path>) -> Res<()> {
    publish(path, expected, backup, false, |out| {
        out.write_all(bytes).map_err(|e| e.to_string())
    })
}
// A session can contain many large drafts. Serialize directly into the staged
// file, and rotate the recovery copy only after the new data is durable.
pub fn checkpoint(
    path: &Path,
    previous: &Path,
    write: impl FnOnce(&mut fs::File) -> Res<()>,
) -> Res<()> {
    publish(path, None, Some(previous), true, write)
}
fn publish(
    path: &Path,
    expected: Option<&str>,
    backup: Option<&Path>,
    rotate: bool,
    write: impl FnOnce(&mut fs::File) -> Res<()>,
) -> Res<()> {
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let tmp = path.with_file_name(format!(
        ".mte-{}-{}-{}.tmp",
        std::process::id(),
        now(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let mut out = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .map_err(|e| e.to_string())?;
    let result = (|| -> Res<()> {
        write(&mut out)?;
        out.sync_all().map_err(|e| e.to_string())?;
        drop(out);
        let exists = path.try_exists().map_err(|e| e.to_string())?;
        if exists {
            let md = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
            if !md.is_file() || md.permissions().readonly() || md.file_attributes() & 0x400 != 0 {
                return Err("Save to a regular writable file using Save As.".into());
            }
        }
        if let Some(hash) = expected {
            if (hash.is_empty() && exists)
                || (!hash.is_empty()
                    && (!exists || digest(&fs::read(path).map_err(|e| e.to_string())?) != hash))
            {
                return Err(
                    "File changed on disk. Save As to another name or reopen it before replacing."
                        .into(),
                );
            }
        }
        if let Some(old) = backup.filter(|p| p.exists()) {
            if !rotate {
                return Err("The backup already exists.".into());
            }
            if exists {
                fs::remove_file(old).map_err(|e| e.to_string())?;
            }
        }
        let old = backup.map(wide);
        let ok = unsafe {
            if exists {
                ReplaceFileW(
                    wide(path).as_ptr(),
                    wide(&tmp).as_ptr(),
                    old.as_ref().map_or(null(), |s| s.as_ptr()),
                    0,
                    null(),
                    null(),
                )
            } else {
                MoveFileExW(
                    wide(&tmp).as_ptr(),
                    wide(path).as_ptr(),
                    MOVEFILE_WRITE_THROUGH,
                )
            }
        };
        if ok == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
pub fn now() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}
pub fn runtime_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("BillsWorkbench")
        .join("MyTextEditor")
}
pub fn extension(path: &Path) -> String {
    path.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase()
}
pub fn name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip() {
        for enc in FORMATS {
            let s = if enc == "Windows-1252" {
                "café €\r\nfoo\n"
            } else {
                "café 🦀\r\nfoo\n"
            };
            let b = encode(s, enc).unwrap();
            assert_eq!(decode(&b).unwrap(), (s.into(), enc));
        }
        assert!(encode("🦀", "Windows-1252").is_err());
        assert!(decode(&[0, 22, 15]).is_err());
        assert!(decode(&[255, 254, 33]).is_err());
    }
    #[test]
    fn conflicts_and_backup() {
        let dir = std::env::temp_dir().join(format!("mte-test-{}-{}", std::process::id(), now()));
        fs::create_dir(&dir).unwrap();
        let p = dir.join("東京.txt");
        let bak = dir.join("old.bak");
        atomic(&p, b"old", Some(""), None).unwrap();
        assert!(atomic(&p, b"bad", Some(""), None).is_err());
        assert!(atomic(&p, b"bad", Some("outdated"), None).is_err());
        atomic(&p, b"edited", Some(&digest(b"old")), Some(&bak)).unwrap();
        assert_eq!(fs::read(&bak).unwrap(), b"old");
        assert_eq!(fs::read(&p).unwrap(), b"edited");
        fs::remove_file(p).unwrap();
        fs::remove_file(bak).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}

#[test]
fn interrupted_recovery_never_consumes_last_checkpoint() {
    let dir = std::env::temp_dir().join(format!("mte-checkpoint-{}-{}", std::process::id(), now()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("session.json");
    let previous = dir.join("session.previous.json");
    fs::write(&path, b"latest").unwrap();
    fs::write(&previous, b"prior").unwrap();
    let fail = checkpoint(&path, &previous, |f| {
        f.write_all(b"partial").unwrap();
        Err("simulated interruption".into())
    });
    assert!(fail.is_err());
    assert_eq!(fs::read(&path).unwrap(), b"latest");
    assert_eq!(fs::read(&previous).unwrap(), b"prior");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
    fs::remove_dir_all(dir).unwrap();
}
