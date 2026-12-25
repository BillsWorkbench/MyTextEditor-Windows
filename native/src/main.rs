#![windows_subsystem = "windows"]
mod editor;
mod messages;
mod occurrences;
mod render_check;
use editor::{Document, Editor};
use messages::*;
use std::{
    cell::Cell,
    ffi::{OsStr, OsString},
    mem::{size_of, zeroed},
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::Path,
    ptr::{null, null_mut},
    time::Instant,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{LibraryLoader::GetModuleHandleW, ProcessStatus::*, Threading::*},
    UI::{
        Controls::{Dialogs::*, *},
        HiDpi::*,
        Input::KeyboardAndMouse::*,
        WindowsAndMessaging::*,
    },
};
fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}

const OPEN: usize = 101;
const MATCHES: usize = 102;
const CLOSE: usize = 103;
const MEASURE: u32 = WM_APP + 1;
#[derive(Clone, Copy)]
struct State {
    ed: Editor,
    bar: HWND,
    start: Instant,
    python: bool,
    bench: bool,
    ready: bool,
    painted: Option<u128>,
    open_us: u128,
}
// Win32 can synchronously re-enter the window procedure. Do not hold a mutable
// borrow over calls to the editor, dialogs, or the message pump.
thread_local! {static STATE:Cell<Option<State>>=const{Cell::new(None)};}
fn state() -> Option<State> {
    STATE.get()
}
fn update(f: impl FnOnce(&mut State)) {
    if let Some(mut s) = state() {
        f(&mut s);
        STATE.set(Some(s));
    }
}
fn error(w: HWND, text: &str) {
    unsafe {
        MessageBoxW(
            w,
            wide(text).as_ptr(),
            wide("MyTextEditor · Prototype").as_ptr(),
            MB_ICONERROR,
        );
    }
}
fn discard(w: HWND, ed: Editor) -> bool {
    ed.query(SCI_GETMODIFY) == 0
        || unsafe {
            MessageBoxW(w,wide("Discard your changes? This benchmark has no Save command. Copy any edits you want to keep first.").as_ptr(),wide("Unsaved changes").as_ptr(),MB_YESNO|MB_DEFBUTTON2|MB_ICONWARNING)==IDYES
        }
}
fn status(s: State) {
    let lang = if s.python { "Python" } else { "Text" };
    let count = s.ed.query(SCI_GETSELECTIONS);
    let summary = occurrences::label()
        .unwrap_or_else(|| format!("{count} selection{}", if count == 1 { "" } else { "s" }));
    let msg = format!(
        "   {lang}    |    {} lines    |    {} bytes    |    {summary}    |    In-memory only · Saving disabled",
        s.ed.query(SCI_GETLINECOUNT),
        s.ed.query(SCI_GETLENGTH),
    );
    unsafe {
        SetWindowTextW(s.bar, wide(msg).as_ptr());
    }
}
fn load(w: HWND, path: &Path) -> Result<(), String> {
    let start = Instant::now();
    let doc = Document::read(path)?;
    let s = state().unwrap();
    if !discard(w, s.ed) {
        return Ok(());
    }
    update(|a| {
        a.ready = false;
        a.python = doc.python;
    });
    s.ed.load(&doc)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    unsafe {
        SetWindowTextW(
            w,
            wide(format!("{name} — MyTextEditor · Rust prototype")).as_ptr(),
        );
        SetFocus(s.ed.hwnd);
    }
    update(|a| {
        a.open_us = start.elapsed().as_micros();
        a.painted = None;
        a.ready = true;
    });
    occurrences::schedule(w, true);
    status(state().unwrap());
    unsafe {
        InvalidateRect(s.ed.hwnd, null(), 0);
    }
    Ok(())
}
unsafe fn pick(w: HWND) {
    unsafe {
        let mut buf = vec![0u16; 32768];
        let filters = wide("Python and text files\0*.py;*.pyw;*.txt;*.md\0All files\0*.*\0");
        let mut ofn: OPENFILENAMEW = zeroed();
        ofn.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = w;
        ofn.lpstrFilter = filters.as_ptr();
        ofn.lpstrFile = buf.as_mut_ptr();
        ofn.nMaxFile = buf.len() as u32;
        ofn.Flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST;
        if GetOpenFileNameW(&mut ofn) != 0 {
            let path = OsString::from_wide(&buf[..buf.iter().position(|&x| x == 0).unwrap()]);
            if let Err(e) = load(w, Path::new(&path)) {
                error(w, &e)
            }
        } else if CommDlgExtendedError() != 0 {
            error(w, "Could not open the file picker.")
        }
        if let Some(s) = state() {
            SetFocus(s.ed.hwnd);
        }
    }
}
unsafe extern "system" fn window(w: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    unsafe {
        if let Some(s) = state() {
            match msg {
                WM_SIZE => {
                    let mut r: RECT = zeroed();
                    GetClientRect(w, &mut r);
                    SendMessageW(s.bar, WM_SIZE, 0, 0);
                    let mut b: RECT = zeroed();
                    GetWindowRect(s.bar, &mut b);
                    MoveWindow(
                        s.ed.hwnd,
                        0,
                        0,
                        (r.right - occurrences::width(w)).max(0),
                        (r.bottom - b.bottom + b.top).max(0),
                        1,
                    );
                    InvalidateRect(w, null(), 0);
                    occurrences::schedule(w, false);
                    return 0;
                }
                WM_PAINT => {
                    occurrences::paint(w, s.ed);
                    return 0;
                }
                WM_LBUTTONDOWN => {
                    let p = POINT {
                        x: lp as i16 as i32,
                        y: (lp >> 16) as i16 as i32,
                    };
                    if occurrences::point(w, s.ed, p, true) {
                        return 0;
                    }
                }
                WM_SETCURSOR if wp == w as usize && lp as u16 == HTCLIENT as u16 => {
                    let mut p: POINT = zeroed();
                    if GetCursorPos(&mut p) != 0
                        && ScreenToClient(w, &mut p) != 0
                        && occurrences::point(w, s.ed, p, false)
                    {
                        SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                        return 1;
                    }
                }
                occurrences::REFRESH | WM_TIMER
                    if msg == occurrences::REFRESH || wp == occurrences::SCAN_TIMER =>
                {
                    occurrences::refresh(w, s.ed, msg == WM_TIMER);
                    status(s);
                    return 0;
                }
                WM_SETFOCUS => {
                    SetFocus(s.ed.hwnd);
                    return 0;
                }
                WM_COMMAND => {
                    match wp & 0xffff {
                        OPEN => pick(w),
                        MATCHES => s.ed.select_matches(),
                        CLOSE => {
                            PostMessageW(w, WM_CLOSE, 0, 0);
                        }
                        _ => {}
                    }
                    return 0;
                }
                WM_NOTIFY if lp != 0 => {
                    let hdr = &*(lp as *const NMHDR);
                    if hdr.hwndFrom == s.ed.hwnd && s.ready {
                        if hdr.code == SCN_PAINTED && s.painted.is_none() {
                            let elapsed = s.start.elapsed().as_micros();
                            update(|a| a.painted = Some(elapsed));
                            if s.bench {
                                PostMessageW(w, MEASURE, 0, 0);
                            }
                        } else if hdr.code == SCN_MODIFIED {
                            occurrences::schedule(w, true);
                        } else if hdr.code == SCN_UPDATEUI {
                            occurrences::schedule(w, false);
                            s.ed.resize_margin();
                        }
                    }
                }
                MEASURE if s.bench => {
                    let mut mem: PROCESS_MEMORY_COUNTERS_EX = zeroed();
                    mem.cb = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
                    K32GetProcessMemoryInfo(
                        GetCurrentProcess(),
                        (&mut mem as *mut PROCESS_MEMORY_COUNTERS_EX).cast(),
                        mem.cb,
                    );
                    println!(
                        "{},{},{},{},{},{},{},{}",
                        s.painted.unwrap_or_default(),
                        s.open_us,
                        s.ed.query(SCI_GETLENGTH),
                        s.ed.query(SCI_GETENDSTYLED),
                        s.ed.query(SCI_GETSTYLEAT),
                        mem.WorkingSetSize,
                        mem.PrivateUsage,
                        GetFocus() == s.ed.hwnd
                    );
                    if std::env::var_os("MTE_CHECK_PALETTE").is_some() {
                        let [k, c, n] = render_check::palette(s.ed);
                        eprintln!("{k},{c},{n}");
                    }
                    DestroyWindow(w);
                    return 0;
                }
                WM_CLOSE => {
                    if discard(w, s.ed) {
                        DestroyWindow(w);
                    }
                    return 0;
                }
                WM_DESTROY => {
                    STATE.set(None);
                    PostQuitMessage(0);
                    return 0;
                }
                _ => {}
            }
        }
        DefWindowProcW(w, msg, wp, lp)
    }
}
fn main() {
    let start = Instant::now();
    let mut args = std::env::args_os().skip(1).peekable();
    let bench = args.peek().is_some_and(|x| x == "--bench");
    if bench {
        args.next();
    }
    let path = args.next();
    if let Err(e) = unsafe { run(start, bench, path) } {
        if bench {
            eprintln!("{e}");
            std::process::exit(1)
        } else {
            error(null_mut(), &e)
        }
    }
}
unsafe fn run(start: Instant, bench: bool, path: Option<OsString>) -> Result<(), String> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        InitCommonControlsEx(&INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_BAR_CLASSES,
        });
        let instance = GetModuleHandleW(null());
        let class = wide("MTE.Windows.Native");
        let mut wc: WNDCLASSW = zeroed();
        wc.lpszClassName = class.as_ptr();
        wc.hInstance = instance;
        wc.lpfnWndProc = Some(window);
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        wc.hIcon = LoadIconW(null_mut(), IDI_APPLICATION);
        if RegisterClassW(&wc) == 0 {
            return Err("Window class registration failed".into());
        }
        let menu = CreateMenu();
        let file = CreatePopupMenu();
        AppendMenuW(file, MF_STRING, OPEN, wide("&Open…\tCtrl+O").as_ptr());
        AppendMenuW(file, MF_STRING, CLOSE, wide("E&xit\tAlt+F4").as_ptr());
        AppendMenuW(menu, MF_POPUP, file as usize, wide("&File").as_ptr());
        let edit = CreatePopupMenu();
        AppendMenuW(
            edit,
            MF_STRING,
            MATCHES,
            wide("Select all &matches\tCtrl+Shift+L").as_ptr(),
        );
        AppendMenuW(menu, MF_POPUP, edit as usize, wide("&Edit").as_ptr());
        let w = CreateWindowExW(
            0,
            class.as_ptr(),
            wide("Untitled — MyTextEditor · Rust prototype").as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1050,
            680,
            null_mut(),
            menu,
            instance,
            null(),
        );
        if w.is_null() {
            return Err("Could not create the window".into());
        }
        let ed = Editor::new(w)?;
        let bar = CreateWindowExW(
            0,
            wide("msctls_statusbar32").as_ptr(),
            null(),
            WS_VISIBLE | WS_CHILD,
            0,
            0,
            0,
            0,
            w,
            null_mut(),
            instance,
            null(),
        );
        if bar.is_null() {
            return Err("Could not create status bar".into());
        }
        STATE.set(Some(State {
            ed,
            bar,
            start,
            bench,
            ready: false,
            painted: None,
            open_us: 0,
            python: false,
        }));
        SendMessageW(w, WM_SIZE, 0, 0);
        if let Some(p) = path {
            load(w, Path::new(&p))?;
        }
        update(|a| a.ready = true);
        status(state().unwrap());
        ShowWindow(w, SW_SHOWNORMAL);
        SetFocus(ed.hwnd);
        UpdateWindow(w);
        let mut m: MSG = zeroed();
        loop {
            let result = GetMessageW(&mut m, null_mut(), 0, 0);
            if result == 0 {
                break;
            }
            if result < 0 {
                return Err("Message loop failure".into());
            }
            if m.message == WM_KEYDOWN
                && m.hwnd == ed.hwnd
                && GetKeyState(VK_CONTROL as i32) < 0
                && GetKeyState(VK_MENU as i32) >= 0
            {
                let shift = GetKeyState(VK_SHIFT as i32) < 0;
                match (m.wParam as u16, shift) {
                    (VK_O, false) => {
                        pick(w);
                        continue;
                    }
                    (VK_L, true) => {
                        ed.select_matches();
                        continue;
                    }
                    _ => {}
                }
            }
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        Ok(())
    }
}
