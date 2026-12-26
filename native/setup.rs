//! Standalone, per-user installer built by package.ps1.
#![windows_subsystem = "windows"]
use std::{
    env,
    ffi::OsString,
    fs, io,
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::Command,
};

const VERSION: &str = env!("MTE_VERSION");
const FILES: &[(&str, &[u8])] = &[
    (
        "MyTextEditor.exe",
        include_bytes!("target/release/mytexteditor-native.exe"),
    ),
    (
        "scintilla-license.txt",
        include_bytes!("scintilla-license.txt"),
    ),
    ("lexilla-license.txt", include_bytes!("lexilla-license.txt")),
    (
        "THIRD-PARTY.txt",
        include_bytes!("target/dist/THIRD-PARTY.txt"),
    ),
    ("README.md", include_bytes!("README.md")),
    ("installed.txt", VERSION.as_bytes()),
];

#[link(name = "user32")]
unsafe extern "system" {
    fn MessageBoxW(owner: usize, text: *const u16, caption: *const u16, flags: u32) -> i32;
}
fn message(text: &str, flags: u32) -> i32 {
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
    unsafe {
        MessageBoxW(
            0,
            wide(text).as_ptr(),
            wide("MyTextEditor Setup").as_ptr(),
            flags,
        )
    }
}
fn folder(key: &str) -> io::Result<PathBuf> {
    env::var_os(key)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| io::Error::other(format!("Missing {key}")))
}
fn verify_payload(dir: &Path) -> io::Result<()> {
    for &(name, data) in FILES {
        if fs::read(dir.join(name))? != data {
            return Err(io::Error::other(format!(
                "Cannot verify {name}. A different build may already be installed."
            )));
        }
    }
    Ok(())
}
fn extract(root: &Path) -> io::Result<PathBuf> {
    let dest = root.join(VERSION);
    if dest.exists() {
        verify_payload(&dest)?;
        return Ok(dest);
    }
    let staging = root.join(format!(".install-{}", std::process::id()));
    fs::create_dir(&staging)?;
    let result = (|| {
        for &(name, data) in FILES {
            fs::write(staging.join(name), data)?;
        }
        verify_payload(&staging)?;
        fs::rename(&staging, &dest)
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&staging);
    }
    result?;
    Ok(dest)
}
// WScript expands 8.3 directory aliases when reading a shortcut back.
// Use the same long name when creating it and checking its destination.
fn shortcut_directory(dir: &Path) -> io::Result<PathBuf> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLongPathNameW(path: *const u16, output: *mut u16, capacity: u32) -> u32;
    }
    let path: Vec<_> = dir.as_os_str().encode_wide().chain([0]).collect();
    let mut buffer = vec![0u16; 260];
    loop {
        // The input is NUL-terminated and the capacity is in UTF-16 code units.
        let len =
            unsafe { GetLongPathNameW(path.as_ptr(), buffer.as_mut_ptr(), buffer.len() as u32) };
        if len == 0 {
            return Err(io::Error::last_os_error());
        }
        if (len as usize) < buffer.len() {
            return Ok(OsString::from_wide(&buffer[..len as usize]).into());
        }
        buffer.resize(len as usize, 0);
    }
}
fn shortcut(dest: &Path, verify: bool) -> io::Result<()> {
    let dest = shortcut_directory(dest)?;
    // Pass paths as data, including usernames with quotes or special characters.
    let script = r#"
        $ErrorActionPreference='Stop'
        $dir=if ($env:MTE_VERIFY -eq '1') { Split-Path -Parent $env:MTE_DIR } else { [Environment]::GetFolderPath('Programs') }
        $shell=New-Object -ComObject WScript.Shell
        $target=Join-Path $env:MTE_DIR 'MyTextEditor.exe'
        $link=Join-Path $dir 'MyTextEditor.lnk'
        $temp=Join-Path $dir ("MyTextEditor-" + [guid]::NewGuid() + ".lnk")
        $item=$shell.CreateShortcut($temp)
        $item.TargetPath=$target
        $item.WorkingDirectory=$env:MTE_DIR
        $item.Save()
        if ($shell.CreateShortcut($temp).TargetPath -ne $target) {throw 'Cannot verify shortcut'}
        if ([IO.File]::Exists($link)) { [IO.File]::Replace($temp,$link,[System.Management.Automation.Language.NullString]::Value) }
        else { [IO.File]::Move($temp,$link) }
        if ($shell.CreateShortcut($link).TargetPath -ne $target) {throw 'Shortcut points to the wrong version'}
    "#;
    let result =
        Command::new(folder("SystemRoot")?.join(r"System32\WindowsPowerShell\v1.0\powershell.exe"))
            .creation_flags(0x08000000)
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .env("MTE_DIR", dest)
            .env("MTE_VERIFY", if verify { "1" } else { "0" })
            .output()?;
    if !result.status.success() {
        return Err(io::Error::other(format!(
            "Cannot create shortcut. {}",
            String::from_utf8_lossy(&result.stderr)
        )));
    }
    Ok(())
}
fn run(mode: &str) -> io::Result<()> {
    if mode == "--verify" {
        let root = env::temp_dir().join(format!("MyTextEditor-test-{}", std::process::id()));
        fs::create_dir(&root)?;
        let result = (|| {
            // Simulate an existing version, its shortcut and an unrelated draft.
            // All operations stay inside the disposable verification directory.
            let prior = root.join("previous");
            fs::create_dir(&prior)?;
            let old = prior.join("MyTextEditor.exe");
            fs::write(&old, b"prior payload")?;
            shortcut(&prior, true)?;
            let draft = root.join("session.json");
            fs::write(&draft, b"preserved draft")?;
            let dest = extract(&root)?;
            shortcut(&dest, true)?;
            shortcut(&extract(&root)?, true)?;
            verify_payload(&dest)?;
            if fs::read(&old)? != b"prior payload" {
                return Err(io::Error::other("Earlier version changed"));
            }
            // Exercise the documented manual uninstall, preserving unrelated data.
            fs::remove_file(root.join("MyTextEditor.lnk"))?;
            for (name, _) in FILES {
                fs::remove_file(dest.join(name))?;
            }
            fs::remove_dir(&dest)?;
            if fs::read(&draft)? != b"preserved draft" || dest.exists() {
                return Err(io::Error::other("Uninstall verification failed"));
            }
            Ok(())
        })();
        fs::remove_dir_all(root)?;
        return result;
    }
    let root = folder("LOCALAPPDATA")?.join(r"Programs\MyTextEditor");
    if mode.is_empty()
        && message(
            &format!(
                "Install MyTextEditor {VERSION} for this account in {} and add it to the Start menu?\n\nThe installed editor checks GitHub for updates on startup. You can turn this off under Settings.",
                root.display()
            ),
            0x41,
        ) != 1
    {
        return Ok(());
    }
    fs::create_dir_all(&root)?;
    let dest = extract(&root)?;
    shortcut(&dest, false)?;
    if mode.is_empty() {
        message(
            "Installation complete. Open MyTextEditor from the Start menu.",
            0x40,
        );
    }
    Ok(())
}
fn main() {
    let mode = env::args().nth(1).unwrap_or_default();
    if !matches!(mode.as_str(), "" | "--verify" | "--update") {
        std::process::exit(2);
    }
    if let Err(e) = run(&mode) {
        if mode.is_empty() {
            message(&e.to_string(), 0x10);
        }
        eprintln!("{e}");
        std::process::exit(1);
    }
}
