//! Optional per-user file and folder verbs. Never take over a default app.
use super::*;
use windows_sys::Win32::System::{DataExchange::COPYDATASTRUCT, Registry::*};
const VERBS: [&str; 2] = [
    r"Software\Classes\*\shell\BillsWorkbench.MyTextEditor",
    r"Software\Classes\Directory\shell\BillsWorkbench.MyTextEditor",
];
const LABEL: &str = "Open with MyTextEditor";
pub const CLASS: &str = "BillsWorkbench.MyTextEditor.4";
pub const OPEN_PATHS: u32 = WM_APP + 8;
const SIGNATURE: usize = 0x4D544534;
thread_local! {static QUEUE:RefCell<Vec<PathBuf>>=const{RefCell::new(Vec::new())};}
fn command(exe: &Path) -> String {
    format!("\"{}\" \"%1\"", exe.display())
}
fn get(key: &str) -> Option<String> {
    let mut buf = vec![0u16; 32768];
    let mut bytes = (buf.len() * 2) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(key).as_ptr(),
            null(),
            RRF_RT_REG_SZ,
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if status != 0 {
        return None;
    }
    Some(String::from_utf16_lossy(
        &buf[..(bytes as usize / 2).saturating_sub(1)],
    ))
}
fn set(key: &str, name: &str, value: &str) -> Res<()> {
    let value = wide(value);
    let result = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            REG_SZ,
            value.as_ptr().cast(),
            (value.len() * 2) as u32,
        )
    };
    if result != 0 {
        return Err(std::io::Error::from_raw_os_error(result as i32).to_string());
    }
    Ok(())
}
pub fn enabled() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let expected = command(&exe);
    VERBS
        .iter()
        .all(|key| get(&format!(r"{key}\command")).as_ref() == Some(&expected))
}
pub fn toggle(w: HWND) -> Res<()> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let remove = enabled();
    let ask = if remove {
        "Remove Open with MyTextEditor from the file and folder menus for this Windows account?"
            .to_owned()
    } else {
        format!(
            "Add Open with MyTextEditor to the file and folder menus for this Windows account?\n\n{}\n\nOn Windows 11, look under Show more options.",
            exe.display()
        )
    };
    if dialog(w, &ask, MB_YESNO | MB_ICONQUESTION) != IDYES {
        return Ok(());
    }
    for key in VERBS {
        if remove {
            let result = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide(key).as_ptr()) };
            if result != 0 {
                return Err(std::io::Error::from_raw_os_error(result as i32).to_string());
            }
        } else {
            set(&format!(r"{key}\command"), "", &command(&exe))?;
            set(key, "Icon", &format!("\"{}\",0", exe.display()))?;
            set(key, "", LABEL)?;
        }
    }
    Ok(())
}
fn decode(bytes: &[u8]) -> Option<Vec<PathBuf>> {
    if bytes.len() > 1024 * 1024 {
        return None;
    }
    let paths: Vec<PathBuf> = serde_json::from_slice(bytes).ok()?;
    if paths.len() > 256
        || paths
            .iter()
            .any(|p| !p.is_absolute() || p.as_os_str().encode_wide().any(|c| c == 0))
    {
        return None;
    }
    Some(paths)
}
pub unsafe fn receive(w: HWND, lp: isize) -> isize {
    if lp == 0 {
        return 0;
    }
    let msg = unsafe { &*(lp as *const COPYDATASTRUCT) };
    if msg.dwData != SIGNATURE || msg.lpData.is_null() || msg.cbData > 1024 * 1024 {
        return 0;
    }
    let Some(paths) =
        decode(unsafe { std::slice::from_raw_parts(msg.lpData.cast::<u8>(), msg.cbData as usize) })
    else {
        return 0;
    };
    QUEUE.with_borrow_mut(|q| q.extend(paths));
    unsafe { PostMessageW(w, OPEN_PATHS, 0, 0) as isize }
}
pub fn waiting() -> bool {
    QUEUE.with_borrow(|q| !q.is_empty())
}
pub fn drain(app: &mut App) {
    let paths = QUEUE.with(|q| q.take());
    unsafe {
        if IsIconic(app.w) != 0 {
            ShowWindow(app.w, SW_RESTORE);
        }
        SetForegroundWindow(app.w);
    }
    for p in paths {
        if let Err(e) = app.open(&p, true) {
            error(app.w, &e);
        }
    }
    app.snapshot_later();
}
pub fn forward(paths: &[PathBuf]) -> bool {
    unsafe {
        let w = FindWindowW(wide(CLASS).as_ptr(), null());
        if w.is_null() {
            return false;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(w, &mut pid);
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return false;
        }
        let mut image = vec![0u16; 32768];
        let mut len = image.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, image.as_mut_ptr(), &mut len);
        CloseHandle(handle);
        if ok == 0 {
            return false;
        }
        let other = PathBuf::from(OsString::from_wide(&image[..len as usize]));
        if !std::env::current_exe().is_ok_and(|exe| files::same(&exe, &other)) {
            return false;
        }
        let Ok(paths) = paths
            .iter()
            .map(std::path::absolute)
            .collect::<std::io::Result<Vec<_>>>()
        else {
            return false;
        };
        let Ok(mut data) = serde_json::to_vec(&paths) else {
            return false;
        };
        let msg = COPYDATASTRUCT {
            dwData: SIGNATURE,
            cbData: data.len() as u32,
            lpData: data.as_mut_ptr().cast(),
        };
        let mut reply = 0;
        AllowSetForegroundWindow(pid);
        SendMessageTimeoutW(
            w,
            WM_COPYDATA,
            0,
            (&msg as *const COPYDATASTRUCT) as isize,
            SMTO_ABORTIFHUNG,
            3000,
            &mut reply,
        ) != 0
            && reply != 0
    }
}
#[test]
fn explorer_arguments() {
    assert_eq!(
        command(Path::new(r"C:\Test Folder\Editor.exe")),
        r#""C:\Test Folder\Editor.exe" "%1""#
    );
    let files = vec![
        PathBuf::from(r"C:\Test Folder\a & b.py"),
        PathBuf::from(r"\\host\share\abc"),
    ];
    assert_eq!(decode(&serde_json::to_vec(&files).unwrap()).unwrap(), files);
    assert!(decode(br#"["--bench"]"#).is_none());
    assert!(decode(b"invalid").is_none());
}

#[test]
fn native_open_message() {
    unsafe {
        let name = wide(&format!("MTE.Test.{}", std::process::id()));
        let mut wc: WNDCLASSW = zeroed();
        wc.lpszClassName = name.as_ptr();
        wc.hInstance = GetModuleHandleW(null());
        wc.lpfnWndProc = Some(window);
        assert_ne!(RegisterClassW(&wc), 0);
        let w = CreateWindowExW(
            0,
            name.as_ptr(),
            null(),
            WS_POPUP,
            0,
            0,
            600,
            370,
            null_mut(),
            null_mut(),
            wc.hInstance,
            null(),
        );
        assert!(!w.is_null());
        let files = vec![PathBuf::from(r"C:\Test Folder\read me.py")];
        let mut packet = serde_json::to_vec(&files).unwrap();
        let msg = COPYDATASTRUCT {
            dwData: SIGNATURE,
            cbData: packet.len() as u32,
            lpData: packet.as_mut_ptr().cast(),
        };
        assert_eq!(
            SendMessageW(w, WM_COPYDATA, 0, (&msg as *const COPYDATASTRUCT) as isize),
            1
        );
        drop(packet);
        assert_eq!(QUEUE.with(|q| q.take()), files);
        DestroyWindow(w);
        UnregisterClassW(name.as_ptr(), wc.hInstance);
    }
}
