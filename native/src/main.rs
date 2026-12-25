#![windows_subsystem = "windows"]
mod bundle;
mod chrome;
mod code;
mod commands;
mod compare;
mod dialogs;
mod disk;
mod editor;
mod explorer;
mod files;
mod language;
mod messages;
mod navigation;
mod occurrences;
mod preview;
mod render_check;
mod search;
#[cfg(test)]
mod smoke;
mod tree;
mod updates;
mod workspace;
use commands::*;
use editor::Editor;
use files::Res;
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
use std::{cell::RefCell, path::PathBuf, sync::mpsc::Receiver};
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
use windows_sys::Win32::{
    System::Com::*,
    UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP},
};
use workspace::{Store, Tab};
fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}

const MEASURE: u32 = WM_APP + 1;
const EDITED: u32 = WM_APP + 3;
const SAVE_DRAFT: usize = 301;
const RENDER: usize = 302;
const POLL: usize = 303;
const RETRY_EDIT: usize = 304;
thread_local! {
    static APP:RefCell<Option<App>>=const{RefCell::new(None)};
    static DARK:Cell<bool>=const{Cell::new(false)};
    static ACTIVE:Cell<HWND>=const{Cell::new(null_mut())};
    static CHANGED:Cell<bool>=const{Cell::new(false)};
}
fn dark() -> bool {
    DARK.get()
}
fn dialog(w: HWND, message: &str, flags: u32) -> i32 {
    unsafe {
        MessageBoxW(
            w,
            wide(message).as_ptr(),
            wide("MyTextEditor").as_ptr(),
            flags,
        )
    }
}
fn error(w: HWND, e: &str) {
    dialog(w, e, MB_ICONERROR | MB_OK);
}
struct App {
    w: HWND,
    ui: chrome::Controls,
    store: Store,
    tabs: Vec<Tab>,
    index: usize,
    serial: usize,
    drag: Option<(usize, usize, i32)>,
    resizing: Option<chrome::Divider>,
    naming: Option<tree::NameAction>,
    tree: navigation::Tree,
    side: bool,
    folder: Option<PathBuf>,
    entries: Vec<PathBuf>,
    preview: Option<Editor>,
    mode: usize,
    case: bool,
    word: bool,
    regex: bool,
    results: Option<search::Results>,
    worker: Option<(search::Cancel, Receiver<Res<search::Results>>)>,
    notice: String,
    title: String,
    start: Instant,
    open_us: u128,
    painted: Option<u128>,
    bench: bool,
    pending: bool,
}
impl App {
    fn new(w: HWND, store: Store, bench: bool, start: Instant) -> Res<Self> {
        let mut ui = chrome::Controls::new(w)?;
        ui.theme(w);
        Ok(App {
            w,
            ui,
            store,
            tabs: vec![],
            index: 0,
            serial: 0,
            drag: None,
            resizing: None,
            naming: None,
            tree: Default::default(),
            side: false,
            folder: None,
            entries: vec![],
            preview: None,
            mode: 0,
            case: false,
            word: false,
            regex: false,
            results: None,
            worker: None,
            notice: String::new(),
            title: String::new(),
            start,
            open_us: 0,
            painted: None,
            bench,
            pending: false,
        })
    }

    fn snapshot_later(&mut self) {
        if !self.bench && !self.pending {
            self.pending = true;
            unsafe {
                SetTimer(self.w, SAVE_DRAFT, 1300, None);
            }
        }
    }
    fn drop_files(&mut self, h: HDROP) -> Res<()> {
        unsafe {
            let n = DragQueryFileW(h, u32::MAX, null_mut(), 0);
            let mut paths = vec![];
            for i in 0..n {
                let mut buf = vec![0u16; 1 + DragQueryFileW(h, i, null_mut(), 0) as usize];
                let len = DragQueryFileW(h, i, buf.as_mut_ptr(), buf.len() as u32);
                if len > 0 {
                    paths.push(PathBuf::from(OsString::from_wide(&buf[..len as usize])));
                }
            }
            DragFinish(h);
            for path in paths {
                self.open(&path, true)?;
            }
            self.snapshot_later();
        }
        Ok(())
    }
    fn key(&mut self, key: u16, target: HWND) -> Res<bool> {
        let down = |vk: u16| unsafe { GetKeyState(vk as i32) < 0 };
        let ctrl = down(VK_CONTROL);
        let shift = down(VK_SHIFT);
        let alt = down(VK_MENU);
        if self.naming.is_some() && (target == self.ui.name || key == VK_ESCAPE) {
            match key {
                VK_ESCAPE => self.command(NAME_CANCEL)?,
                VK_RETURN => self.command(NAME_OK)?,
                VK_A if ctrl => unsafe {
                    SendMessageW(target, EM_SETSEL, 0, -1);
                },
                _ => return Ok(false),
            }
            return Ok(true);
        }
        let input = target == self.ui.line || target == self.ui.find || target == self.ui.repl;
        let id = if key == VK_ESCAPE && self.mode != 0 {
            HIDE
        } else if key == VK_ESCAPE && self.results.is_some() {
            CLEARRESULTS
        } else if key == VK_RETURN && target == self.ui.line {
            GO
        } else if key == VK_RETURN
            && target == self.ed().hwnd
            && !ctrl
            && !shift
            && !alt
            && self.store.prefs.autoindent
            && self.ed().query(SCI_GETSELECTIONS) == 1
            && self.ed().query(SCI_GETSELECTIONEMPTY) != 0
        {
            self.ed()
                .newline(self.active().lang, self.store.prefs.indent);
            return Ok(true);
        } else if key == VK_RETURN && input {
            if self.mode >= 3 {
                SCAN
            } else if target == self.ui.repl {
                REPLACE
            } else if shift {
                PREV
            } else {
                NEXT
            }
        } else if target == self.ui.list && key == VK_F2 {
            RENAME
        } else if target == self.ui.list && key == VK_DELETE {
            TRASH
        } else if key == VK_RETURN && target == self.ui.list {
            LIST
        } else if key == VK_RETURN && target == self.ui.results {
            RESULTS
        } else if input && key == VK_TAB && !ctrl && self.mode != 5 {
            unsafe {
                SetFocus(if self.mode % 2 == 0 && target == self.ui.find {
                    self.ui.repl
                } else {
                    self.ui.find
                });
            }
            return Ok(true);
        } else if key == VK_F3 {
            if shift { PREV } else { NEXT }
        } else if ctrl && alt && key == VK_N && !shift {
            NOTE
        } else if ctrl && alt && key == VK_S {
            SAVEALL
        } else if ctrl && !alt {
            match (key, shift) {
                (VK_N, false) => NEW,
                (VK_O, false) => OPEN,
                (VK_O, true) => FOLDER,
                (VK_S, false) => SAVE,
                (VK_S, true) => SAVEAS,
                (VK_W, _) => CLOSETAB,
                (VK_F, false) => FIND,
                (VK_H, false) => SHOWREPLACE,
                (VK_F, true) => FINDDIR,
                (VK_H, true) => REPLACEDIR,
                (VK_L, true) => MATCHES,
                (VK_D, false) => ADDMATCH,
                (VK_D, true) => DUPLICATE,
                (VK_G, false) => GOTO,
                (VK_R, true) => REVERT,
                (VK_P, true) => PIN,
                (VK_OEM_4, true) => FOLD,
                (VK_OEM_6, true) => EXPANDALL,
                (VK_OEM_2, false) => COMMENT,
                (VK_B, false) => SIDEBAR,
                (VK_V, true) => PREVIEW,
                (VK_T, true) => THEME,
                (VK_TAB, false) => NEXTTAB,
                (VK_TAB, true) => PREVTAB,
                (VK_OEM_PLUS | VK_ADD, _) => ZOOMIN,
                (VK_OEM_MINUS | VK_SUBTRACT, _) => ZOOMOUT,
                (VK_0, _) => ZOOMRESET,
                (VK_A, false) if input => {
                    unsafe {
                        SendMessageW(target, EM_SETSEL, 0, -1);
                    }
                    return Ok(true);
                }
                (VK_Y, false) if !input => REDO,
                (VK_Z, true) if !input => REDO,
                _ => return Ok(false),
            }
        } else {
            return Ok(false);
        };
        self.command(id)?;
        Ok(true)
    }
    fn measure(&self) {
        let ed = self.ed();
        unsafe {
            let mut mem: PROCESS_MEMORY_COUNTERS_EX = zeroed();
            mem.cb = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
            K32GetProcessMemoryInfo(
                GetCurrentProcess(),
                (&mut mem as *mut PROCESS_MEMORY_COUNTERS_EX).cast(),
                mem.cb,
            );
            println!(
                "{},{},{},{},{},{},{},{}",
                self.painted.unwrap_or_default(),
                self.open_us,
                ed.query(SCI_GETLENGTH),
                ed.query(SCI_GETENDSTYLED),
                ed.query(SCI_GETSTYLEAT),
                mem.WorkingSetSize,
                mem.PrivateUsage,
                GetFocus() == ed.hwnd
            );
            if std::env::var_os("MTE_SCROLL_CHECK").is_some() {
                let rows = ed.query(SCI_GETLINECOUNT);
                let before = Instant::now();
                for offset in [0.25, 0.5, 0.75, 1.0, 0.0] {
                    let line = ((rows - 1) as f64 * offset) as usize;
                    let position = ed.send(SCI_POSITIONFROMLINE, line, 0);
                    ed.send(SCI_GOTOPOS, position as usize, 0);
                    UpdateWindow(ed.hwnd);
                    if ed.line() != line
                        || (line != 0 && rows > 100 && ed.query(SCI_GETFIRSTVISIBLELINE) == 0)
                    {
                        eprintln!("Scroll failed for line {line}");
                        std::process::exit(2);
                    }
                }
                println!("scroll_us={}", before.elapsed().as_micros());
            }
            if std::env::var_os("MTE_CHECK_PALETTE").is_some() {
                let [k, c, n] = render_check::palette(ed);
                eprintln!("{k},{c},{n}");
            }
        }
    }
    unsafe fn handle(&mut self, msg: u32, wp: usize, lp: isize) -> Res<Option<isize>> {
        unsafe {
            let w = self.w;
            let ed = self.ed();
            match msg {
                explorer::OPEN_PATHS => explorer::drain(self),
                WM_EXITSIZEMOVE => self.snapshot_later(),
                WM_SIZE => self.layout(),
                WM_GETMINMAXINFO => {
                    let info = &mut *(lp as *mut MINMAXINFO);
                    info.ptMinTrackSize = POINT {
                        x: px(w, 566),
                        y: px(w, 345),
                    };
                }
                WM_DPICHANGED => {
                    let r = &*(lp as *const RECT);
                    SetWindowPos(
                        w,
                        null_mut(),
                        r.left,
                        r.top,
                        r.right - r.left,
                        r.bottom - r.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                    self.ui.rescale(w);
                    for t in &self.tabs {
                        t.ed.resize_margin();
                        if !matches!(t.lang, "Text" | "INI") {
                            t.ed.send(SCI_SETMARGINWIDTHN, 2, px(w, 16) as isize);
                        }
                    }
                    self.layout();
                    self.snapshot_later();
                }
                WM_SETFOCUS => {
                    SetFocus(ed.hwnd);
                }
                WM_PAINT => {
                    let mut ps: PAINTSTRUCT = zeroed();
                    let dc = BeginPaint(w, &mut ps);
                    self.paint(dc);
                    EndPaint(w, &ps);
                }
                WM_ERASEBKGND => return Ok(Some(1)),
                WM_HOTKEY if wp == NOTE => self.command(NOTE)?,
                WM_INITMENU => dialogs::sync(self),
                WM_DROPFILES => self.drop_files(wp as HDROP)?,
                WM_CONTEXTMENU if wp as HWND == self.ui.list => self.tree_menu(lp)?,
                WM_MOUSELEAVE => self.ui.hover(w, None),
                WM_RBUTTONUP | WM_MOUSEMOVE | WM_LBUTTONUP => {
                    let p = POINT {
                        x: lp as i16 as i32,
                        y: (lp >> 16) as i16 as i32,
                    };
                    if msg == WM_MOUSEMOVE && self.resizing.is_none() && self.drag.is_none() {
                        self.ui.hover(w, Some(p));
                    }
                    let target = self.tab_at(p);
                    if msg == WM_RBUTTONUP {
                        if let Some(i) = target {
                            self.tab_menu(i, p)?;
                        }
                    } else if let Some(divider) = self.resizing {
                        self.resize_pane(divider, p);
                        if msg == WM_LBUTTONUP {
                            self.resizing = None;
                            ReleaseCapture();
                            self.snapshot_later();
                        }
                    } else if let Some((from, to, origin)) = self.drag {
                        let target = target.filter(|_| (p.x - origin).abs() >= px(w, 5));
                        if msg == WM_LBUTTONUP {
                            self.drag = None;
                            ReleaseCapture();
                            if let Some(i) = target {
                                self.move_tab(from, i);
                            }
                            InvalidateRect(w, null(), 0);
                        } else if target.unwrap_or(from) != to {
                            self.drag = Some((from, target.unwrap_or(from), origin));
                            InvalidateRect(w, null(), 0);
                        }
                    } else {
                        return Ok(None);
                    }
                }
                WM_CAPTURECHANGED | WM_CANCELMODE => {
                    self.resizing = None;
                    self.drag = None;
                    InvalidateRect(w, null(), 0);
                }
                WM_LBUTTONDOWN | WM_MBUTTONDOWN => {
                    let p = POINT {
                        x: lp as i16 as i32,
                        y: (lp >> 16) as i16 as i32,
                    };
                    if let Some(divider) = self.divider_at(p).filter(|_| msg == WM_LBUTTONDOWN) {
                        self.resizing = Some(divider);
                        SetCapture(w);
                        SetCursor(LoadCursorW(null_mut(), divider.cursor()));
                    } else if let Some(mut id) = self.ui.hit(p) {
                        if msg == WM_MBUTTONDOWN {
                            if (TAB..TAB_CLOSE).contains(&id) {
                                id = id - TAB + TAB_CLOSE
                            } else {
                                return Ok(None);
                            }
                        }
                        self.command(id)?;
                        if msg == WM_LBUTTONDOWN && (TAB..TAB_CLOSE).contains(&id) {
                            self.drag = Some((id - TAB, id - TAB, p.x));
                            SetCapture(w);
                        }
                    } else {
                        occurrences::point(w, ed, p, true);
                    }
                }
                WM_SETCURSOR if wp == w as usize && lp as u16 == HTCLIENT as u16 => {
                    let mut p: POINT = zeroed();
                    GetCursorPos(&mut p);
                    ScreenToClient(w, &mut p);
                    if let Some(divider) = self.resizing.or_else(|| self.divider_at(p)) {
                        SetCursor(LoadCursorW(null_mut(), divider.cursor()));
                        return Ok(Some(1));
                    }
                    if self.ui.hit(p).is_some() || occurrences::point(w, ed, p, false) {
                        SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                        return Ok(Some(1));
                    }
                    return Ok(None);
                }
                WM_COMMAND => {
                    let id = wp & 0xffff;
                    if lp == 0 || (id == RESULTS && wp >> 16 == LBN_DBLCLK as usize) {
                        self.command(id)?;
                    } else if id == LIST && wp >> 16 == LBN_DBLCLK as usize {
                        let row = SendMessageW(self.ui.list, LB_GETCURSEL, 0, 0) as usize;
                        if self
                            .entries
                            .get(row)
                            .is_some_and(|p| self.tree.dirs.contains(p))
                        {
                            self.command(LIST)?;
                        }
                    }
                }
                WM_TIMER if wp == RETRY_EDIT => {
                    KillTimer(w, wp);
                    PostMessageW(w, EDITED, 0, 0);
                }
                EDITED => {
                    self.notice.clear();
                    self.preview_later();
                    self.snapshot_later();
                    self.update_indicators();
                    InvalidateRect(w, null(), 0);
                }
                WM_NOTIFY if lp != 0 => {
                    let hdr = &*(lp as *const NMHDR);
                    if hdr.hwndFrom == ed.hwnd {
                        match hdr.code {
                            SCN_PAINTED if self.painted.is_none() => {
                                self.painted = Some(self.start.elapsed().as_micros());
                                if self.bench {
                                    PostMessageW(w, MEASURE, 0, 0);
                                }
                            }
                            _ => {}
                        }
                    }
                    return Ok(None);
                }
                occurrences::REFRESH | WM_TIMER
                    if msg == occurrences::REFRESH || wp == occurrences::SCAN_TIMER =>
                {
                    occurrences::refresh(w, ed, msg == WM_TIMER);
                    InvalidateRect(w, null(), 0);
                }
                WM_TIMER if wp == SAVE_DRAFT => {
                    KillTimer(w, wp);
                    self.pending = false;
                    if let Err(e) = self.persist() {
                        self.notice = format!("Recovery failed: {e}");
                        InvalidateRect(w, null(), 0);
                    }
                }
                WM_TIMER if wp == RENDER => {
                    KillTimer(w, wp);
                    self.render()?;
                }
                WM_TIMER if wp == disk::WATCH => {
                    if explorer::waiting() {
                        explorer::drain(self);
                    }
                    self.poll_disk()?;
                }
                WM_TIMER if wp == POLL => self.poll()?,
                MEASURE if self.bench => {
                    self.measure();
                    DestroyWindow(w);
                }
                WM_QUERYENDSESSION => {
                    return Ok(Some((!self.writing() && self.persist().is_ok()) as isize));
                }
                WM_CLOSE => {
                    if self.bench || self.exit()? {
                        self.stop_search();
                        DestroyWindow(w);
                    }
                }
                _ => return Ok(None),
            }
            Ok(Some(0))
        }
    }
}
use chrome::px;
unsafe extern "system" fn window(w: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    unsafe {
        if msg == WM_COPYDATA {
            return explorer::receive(w, lp);
        }
        if msg == WM_DESTROY {
            UnregisterHotKey(w, NOTE as i32);
            PostQuitMessage(0);
            return 0;
        }
        // MoveWindow can synchronously repaint controls while layout holds APP.
        if wp == LIST && lp != 0 {
            match msg {
                WM_MEASUREITEM => {
                    (*(lp as *mut MEASUREITEMSTRUCT)).itemHeight = px(w, 20) as u32;
                    return 1;
                }
                WM_DRAWITEM => {
                    chrome::draw_folder_item(&*(lp as *const DRAWITEMSTRUCT));
                    return 1;
                }
                _ => {}
            }
        }
        if matches!(msg, WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX) {
            let dc = wp as HDC;
            let colors = chrome::palette();
            SetTextColor(dc, colors[2]);
            SetBkColor(dc, colors[1]);
            SetDCBrushColor(dc, colors[1]);
            return GetStockObject(DC_BRUSH) as isize;
        }
        // Scintilla may notify synchronously from an edit command. Queue work until
        // the outer command releases its mutable borrow of the workspace.
        if msg == WM_NOTIFY && lp != 0 && (*(lp as *const NMHDR)).hwndFrom == ACTIVE.get() {
            match (*(lp as *const NMHDR)).code {
                SCN_MODIFIED => {
                    occurrences::schedule(w, true);
                    if !CHANGED.replace(true) && PostMessageW(w, EDITED, 0, 0) == 0 {
                        CHANGED.set(false);
                    }
                    return 0;
                }
                SCN_UPDATEUI | SCN_DOUBLECLICK => {
                    occurrences::schedule(w, false);
                    return 0;
                }
                _ => {}
            }
        }
        // A modal dialog can pump posted messages while APP is still borrowed.
        // Never leave future edit or selection notifications permanently blocked.
        if msg == occurrences::REFRESH {
            occurrences::dequeued();
        }
        if msg == EDITED {
            CHANGED.set(false);
        }
        let r = APP.with(|app| {
            let Ok(mut slot) = app.try_borrow_mut() else {
                // A modal dialog may drain EDITED before its command returns.
                // A timer retries after the modal loop exits without a busy repost.
                if msg == EDITED {
                    SetTimer(w, RETRY_EDIT, 150, None);
                }
                return Ok(None);
            };
            let Some(app) = slot.as_mut() else {
                return Ok(None);
            };
            app.handle(msg, wp, lp)
        });
        match r {
            Ok(Some(v)) => v,
            Ok(None) => DefWindowProcW(w, msg, wp, lp),
            Err(e) => {
                error(w, &e);
                0
            }
        }
    }
}
fn main() {
    let mut args = std::env::args_os().skip(1).peekable();
    let bench = args.peek().is_some_and(|x| x == "--bench");
    if bench {
        args.next();
    }
    let start = Instant::now();
    let paths = args.map(PathBuf::from).collect::<Vec<_>>();
    let res = unsafe { run(start, bench, paths) };
    if let Err(e) = res {
        if bench {
            eprintln!("{e}");
            std::process::exit(1);
        } else {
            error(null_mut(), &e);
        }
    }
}
fn app_icon(instance: HINSTANCE) -> HICON {
    unsafe {
        let icon = LoadIconW(instance, 1 as *const u16);
        if icon.is_null() {
            LoadIconW(null_mut(), IDI_APPLICATION)
        } else {
            icon
        }
    }
}
unsafe fn run(start: Instant, bench: bool, paths: Vec<PathBuf>) -> Res<()> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
        InitCommonControlsEx(&INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_STANDARD_CLASSES,
        });
        let store = match Store::new(files::runtime_dir(), bench) {
            Ok(store) => store,
            Err(_) if !bench && explorer::forward(&paths) => return Ok(()),
            Err(e) => return Err(e),
        };
        DARK.set(store.prefs.dark);
        let instance = GetModuleHandleW(null());
        let class = wide(if bench {
            "BillsWorkbench.MyTextEditor.Bench"
        } else {
            explorer::CLASS
        });
        let mut wc: WNDCLASSW = zeroed();
        wc.lpszClassName = class.as_ptr();
        wc.hInstance = instance;
        wc.lpfnWndProc = Some(window);
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        wc.hIcon = app_icon(instance);
        if RegisterClassW(&wc) == 0 {
            return Err("Window registration failed".into());
        }
        let (x, y, width, height, show) = navigation::window_size(&store.initial["window"]);
        let w = CreateWindowExW(
            0,
            class.as_ptr(),
            wide("MyTextEditor").as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            x,
            y,
            width,
            height,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if w.is_null() {
            return Err("Window creation failed".into());
        }
        dialogs::menus(w);
        DragAcceptFiles(w, 1);
        let mut app = App::new(w, store, bench, start)?;
        if !bench {
            app.restore();
            if app.store.prefs.global_note {
                if let Err(e) = app.note_shortcut(true) {
                    app.notice = e;
                }
            }
        }
        let expected_tabs = paths.len().max(1);
        for path in paths {
            if let Err(e) = app.open(&path, !bench) {
                if bench {
                    return Err(e);
                }
                error(w, &e);
            }
        }
        if app.tabs.is_empty() {
            app.blank()?;
        }
        if bench && std::env::var_os("MTE_CHECK_TABS").is_some() && app.tabs.len() != expected_tabs
        {
            return Err(format!(
                "Expected {expected_tabs} tabs, opened {}",
                app.tabs.len()
            ));
        }
        let ed = app.ed();
        if app.store.prefs.updates && !bench {
            updates::check(w, false);
        }
        APP.with(|s| *s.borrow_mut() = Some(app));
        SendMessageW(w, WM_SIZE, 0, 0);
        if !bench {
            SetTimer(w, disk::WATCH, 350, None);
        }
        ShowWindow(w, show);
        SetFocus(ed.hwnd);
        UpdateWindow(w);
        let list = APP.with_borrow(|slot| slot.as_ref().unwrap().ui.list);
        let mut m: MSG = zeroed();
        loop {
            let result = GetMessageW(&mut m, null_mut(), 0, 0);
            if result == 0 {
                break;
            }
            if result < 0 {
                return Err("Message loop failed".into());
            }
            if let Err(e) = dispatch_input(w, list, &m) {
                error(w, &e);
            }
        }
        APP.with(|s| s.borrow_mut().take());
        CoUninitialize();
        Ok(())
    }
}

unsafe fn dispatch_input(w: HWND, list: HWND, m: &MSG) -> Res<()> {
    unsafe {
        if m.message == WM_KEYDOWN && GetAncestor(m.hwnd, GA_ROOT) != w {
            if !compare::key(m) {
                TranslateMessage(m);
                DispatchMessageW(m);
            }
            return Ok(());
        }
        if m.message == WM_KEYDOWN
            && APP.with_borrow_mut(|slot| slot.as_mut().unwrap().key(m.wParam as u16, m.hwnd))?
        {
            return Ok(());
        }
        if m.message == WM_CHAR
            && m.hwnd == ACTIVE.get()
            && APP.with_borrow(|slot| {
                let a = slot.as_ref().unwrap();
                !a.active().note && a.ed().type_pair(m.wParam, a.active().path.as_deref())
            })
        {
            occurrences::schedule(w, false);
            return Ok(());
        }
        TranslateMessage(m);
        DispatchMessageW(m);
        // Read the final native selection after the control processes the mouse.
        if m.message == WM_LBUTTONUP {
            if m.hwnd == ACTIVE.get() {
                occurrences::schedule(w, false);
            } else if m.hwnd == list {
                APP.with_borrow_mut(|slot| slot.as_mut().unwrap().click_file(m.lParam))?;
            }
        }
        Ok(())
    }
}
