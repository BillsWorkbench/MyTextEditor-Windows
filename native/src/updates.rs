//! The installed edition only consumes stable releases from this repository.
//! A branch push never triggers installation. No GitHub credentials are used.
use super::*;
use std::{
    ffi::c_void,
    sync::atomic::{AtomicBool, Ordering},
};
use windows_sys::Win32::Networking::WinInet::*;
static RUNNING: AtomicBool = AtomicBool::new(false);
const REPO: &str = "BillsWorkbench/MyTextEditor-Windows";
const ASSET: &str = "MyTextEditor-Setup-x64.exe";
const VERSION: &str = env!("CARGO_PKG_VERSION");

struct Internet(*mut c_void);
impl Drop for Internet {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                InternetCloseHandle(self.0);
            }
        }
    }
}
fn download(url: &str, limit: usize) -> Res<Vec<u8>> {
    unsafe {
        let session = Internet(InternetOpenW(
            wide("MyTextEditor Update").as_ptr(),
            INTERNET_OPEN_TYPE_PRECONFIG,
            null(),
            null(),
            0,
        ));
        if session.0.is_null() {
            return Err("Windows networking unavailable".into());
        }
        let file = Internet(InternetOpenUrlW(
            session.0,
            wide(url).as_ptr(),
            null(),
            0,
            INTERNET_FLAG_NO_AUTH
                | INTERNET_FLAG_NO_COOKIES
                | INTERNET_FLAG_NO_UI
                | INTERNET_FLAG_RELOAD
                | INTERNET_FLAG_NO_CACHE_WRITE
                | INTERNET_FLAG_SECURE,
            0,
        ));
        if file.0.is_null() {
            return Err("Could not reach GitHub Releases.".into());
        }
        let mut status = 0u32;
        let mut size = 4;
        if HttpQueryInfoW(
            file.0,
            HTTP_QUERY_STATUS_CODE | HTTP_QUERY_FLAG_NUMBER,
            (&mut status as *mut u32).cast(),
            &mut size,
            null_mut(),
        ) == 0
            || status != 200
        {
            return Err(if status == 404 {
                "No published Windows release found.".into()
            } else {
                format!("Update request failed (HTTP {status}).")
            });
        }
        let mut bytes = Vec::new();
        let mut buf = [0u8; 16384];
        loop {
            let mut n = 0;
            if InternetReadFile(file.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n) == 0 {
                return Err("Update download interrupted".into());
            }
            if n == 0 {
                break;
            }
            if bytes.len() + n as usize > limit {
                return Err("Release file exceeds expected size".into());
            }
            bytes.extend_from_slice(&buf[..n as usize]);
        }
        Ok(bytes)
    }
}
fn version(s: &str) -> Option<[u32; 3]> {
    let v = s.strip_prefix('v').unwrap_or(s);
    if !v.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return None;
    }
    v.split('.')
        .map(str::parse)
        .collect::<Result<Vec<_>, _>>()
        .ok()?
        .try_into()
        .ok()
}
fn release(data: &[u8]) -> Res<Option<(String, String, String)>> {
    let v: serde_json::Value = serde_json::from_slice(data).map_err(|e| e.to_string())?;
    let tag = v["tag_name"].as_str().ok_or("Missing release tag")?;
    if v["draft"] != false || v["prerelease"] != false || version(tag) <= version(VERSION) {
        return Ok(None);
    }
    let url = format!("https://github.com/{REPO}/releases/download/{tag}/{ASSET}");
    let asset = v["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|x| x["name"] == ASSET && x["browser_download_url"] == url)
        .ok_or("No compatible setup file on the release.")?;
    let hash = asset["digest"]
        .as_str()
        .and_then(|s| s.strip_prefix("sha256:"))
        .filter(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit()))
        .ok_or("No SHA-256 digest on the release. Update cancelled.")?;
    Ok(Some((tag.into(), url, hash.to_ascii_lowercase())))
}
fn fetch() -> Res<String> {
    let feed = download(
        &format!("https://api.github.com/repos/{REPO}/releases/latest"),
        1024 * 1024,
    )?;
    apply_feed(&feed, &files::runtime_dir(), download, |path| {
        std::process::Command::new(path)
            .arg("--update")
            .status()
            .map(|s| s.success())
            .map_err(|e| e.to_string())
    })
}
fn apply_feed(
    feed: &[u8],
    dir: &Path,
    download: impl FnOnce(&str, usize) -> Res<Vec<u8>>,
    launch: impl FnOnce(&Path) -> Res<bool>,
) -> Res<String> {
    let Some((tag, url, hash)) = release(feed)? else {
        return Ok("MyTextEditor is up to date.".into());
    };
    let bytes = download(&url, 64 * 1024 * 1024)?;
    if files::digest(&bytes) != hash {
        return Err("Release digest mismatch. Update cancelled.".into());
    }
    let path = dir.join(format!(
        "setup-{tag}-{}-{}.exe",
        std::process::id(),
        files::now()
    ));
    files::atomic(&path, &bytes, Some(""), None)?;
    // Keep the verified file handle open until the installer exits. This is
    // the same write/delete exclusion used when loading bundled libraries.
    let result = bundle::verified(&path, &bytes)
        .map_err(|e| e.to_string())
        .and_then(|_guard| launch(&path));
    let _ = std::fs::remove_file(&path);
    if !result? {
        return Err("Update installation failed. Your current version is unchanged.".into());
    }
    Ok(format!(
        "Installed {tag}. Use the Start menu to open it after closing this window."
    ))
}
pub fn check(w: HWND, manual: bool) {
    let installed = std::env::current_exe().ok().is_some_and(|p| {
        // A portable copy in Downloads must not inherit an unrelated marker.
        std::env::var_os("LOCALAPPDATA").is_some_and(|base| {
            let install = PathBuf::from(base)
                .join(r"Programs\MyTextEditor")
                .join(VERSION);
            p == install.join("MyTextEditor.exe")
                && std::fs::read_to_string(install.join("installed.txt"))
                    .is_ok_and(|s| s == VERSION)
        })
    });
    if !installed {
        if manual {
            dialog(
                w,
                "Automatic updates are available after running MyTextEditor Setup.",
                MB_OK,
            );
        }
        return;
    }
    if RUNNING.swap(true, Ordering::Relaxed) {
        return;
    }
    let parent = w as usize;
    std::thread::spawn(move || {
        let result = fetch();
        RUNNING.store(false, Ordering::Relaxed);
        if manual || result.as_ref().is_ok_and(|s| s.starts_with("Installed ")) {
            dialog(
                parent as HWND,
                &result.unwrap_or_else(|e| e),
                MB_OK | MB_ICONINFORMATION,
            );
        }
    });
}
#[test]
fn update_selection() {
    let mut v = serde_json::json!({"draft":false,"prerelease":false,"tag_name":"v99.0.0","assets":[{"name":ASSET,"browser_download_url":format!("https://github.com/{REPO}/releases/download/v99.0.0/{ASSET}"),"digest":format!("sha256:{}","a".repeat(64))}]});
    assert!(release(v.to_string().as_bytes()).unwrap().is_some());
    v["assets"][0]["digest"] = serde_json::Value::Null;
    assert!(release(v.to_string().as_bytes()).is_err());
    v["prerelease"] = true.into();
    assert!(release(v.to_string().as_bytes()).unwrap().is_none());
    assert!(version("v2.10.0") > version("v2.9.9"));
    assert!(version("../path").is_none());
}

#[test]
fn release_staging_checks_source_hash_and_cleanup() {
    let dir =
        std::env::temp_dir().join(format!("mte-feed-{}-{}", std::process::id(), files::now()));
    std::fs::create_dir(&dir).unwrap();
    let bytes = b"fixture only";
    let url = format!("https://github.com/{REPO}/releases/download/v99.0.0/{ASSET}");
    let mut feed = serde_json::json!({"tag_name":"v99.0.0","draft":false,"prerelease":false,
        "assets":[{"name":ASSET,"browser_download_url":url,"digest":format!("sha256:{}",files::digest(bytes))}]});
    let data = feed.to_string();
    for success in [true, false] {
        let res = apply_feed(
            data.as_bytes(),
            &dir,
            |source, _| {
                assert_eq!(source, url);
                Ok(bytes.to_vec())
            },
            |path| {
                assert_eq!(std::fs::read(path).unwrap(), bytes);
                assert!(std::fs::write(path, b"changed").is_err());
                Ok(success)
            },
        );
        assert_eq!(res.is_ok(), success);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
    }
    assert!(
        apply_feed(
            data.as_bytes(),
            &dir,
            |_, _| Ok(b"mismatch".to_vec()),
            |_| panic!("unexpected install")
        )
        .is_err()
    );
    feed["assets"][0]["browser_download_url"] = "https://example.invalid/file".into();
    assert!(release(feed.to_string().as_bytes()).is_err());
    feed["tag_name"] = VERSION.into();
    assert!(release(feed.to_string().as_bytes()).unwrap().is_none());
    std::fs::remove_dir(dir).unwrap();
}
