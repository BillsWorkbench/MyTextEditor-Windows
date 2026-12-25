use super::*;
use std::sync::atomic::Ordering;
pub const NEW: usize = 101;
pub const OPEN: usize = 102;
pub const FOLDER: usize = 103;
pub const SAVE: usize = 104;
pub const SAVEAS: usize = 105;
pub const SAVEALL: usize = 106;
pub const CLOSETAB: usize = 107;
pub const QUIT: usize = 108;
pub const CLEARRECENT: usize = 109;
pub const RECENT: usize = 110;
pub const UNDO: usize = 130;
pub const REDO: usize = 131;
pub const CUT: usize = 132;
pub const COPY: usize = 133;
pub const PASTE: usize = 134;
pub const SELECTALL: usize = 135;
pub const MATCHES: usize = 136;
pub const ADDMATCH: usize = 137;
pub const COMMENT: usize = 138;
pub const FIND: usize = 141;
pub const SHOWREPLACE: usize = 142;
pub const FINDDIR: usize = 143;
pub const REPLACEDIR: usize = 144;
pub const NEXT: usize = 145;
pub const PREV: usize = 146;
pub const REPLACE: usize = 147;
pub const ALL: usize = 148;
pub const SCAN: usize = 149;
pub const APPLY: usize = 150;
pub const HIDE: usize = 151;
pub const CASE: usize = 152;
pub const WORD: usize = 153;
pub const SCOPE: usize = 154;
pub const SIDEBAR: usize = 160;
pub const FOLLOW: usize = 161;
pub const PREVIEW: usize = 162;
pub const NEXTTAB: usize = 163;
pub const PREVTAB: usize = 164;
pub const TABLIST: usize = 165;
pub const ZOOMIN: usize = 166;
pub const ZOOMOUT: usize = 167;
pub const ZOOMRESET: usize = 168;
pub const THEME: usize = 170;
pub const CURRENT: usize = 171;
pub const SPACES: usize = 172;
pub const INDENT: usize = 173;
pub const TABS: usize = 174;
pub const RESTORE: usize = 175;
pub const UPDATES: usize = 176;
pub const CHECK: usize = 177;
pub const ABOUT: usize = 178;
pub const LIST: usize = 180;
pub const RESULTS: usize = 181;
pub const INPUT: usize = 182;
pub const OUTPUT: usize = 183;
pub const UP: usize = 184;
pub const RELOAD: usize = 185;
pub const CLEARRESULTS: usize = 186;
pub const GOTO: usize = 190;
pub const GO: usize = 191;
pub const FOLD: usize = 192;
pub const FOLDALL: usize = 193;
pub const EXPANDALL: usize = 194;
pub const DUPLICATE: usize = 195;
pub const PIN: usize = 196;
pub const REVERT: usize = 197;
pub const EXPLORER: usize = 198;
pub const AUTOINDENT: usize = 199;
pub const ENC: usize = 200;
pub const EOL: usize = 210;
pub const REGEX: usize = 220;
pub const NOTE: usize = 221;
pub const GLOBAL_NOTE: usize = 222;
pub const COMPARE: usize = 223;
pub const NEW_FILE: usize = 224;
pub const NEW_FOLDER: usize = 225;
pub const RENAME: usize = 226;
pub const TRASH: usize = 227;
pub const NAME_OK: usize = 228;
pub const NAME_CANCEL: usize = 229;
pub const RESET_PANES: usize = 230;
pub const TAB: usize = 1000;
pub const TAB_CLOSE: usize = 32000;

impl App {
    pub fn note_shortcut(&mut self, enable: bool) -> Res<()> {
        unsafe {
            if enable {
                if RegisterHotKey(
                    self.w,
                    NOTE as i32,
                    MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                    VK_N as u32,
                ) == 0
                {
                    self.store.prefs.global_note = false;
                    return Err(
                        "Ctrl+Alt+N is unavailable. Quick Note is still available from File."
                            .into(),
                    );
                }
            } else {
                UnregisterHotKey(self.w, NOTE as i32);
            }
        }
        self.store.prefs.global_note = enable;
        Ok(())
    }
    pub fn update_indicators(&mut self) {
        self.ui.sync_modified(&self.entries, &self.tabs);
        let tab = self.active();
        let title = format!(
            "{}{} — MyTextEditor",
            if tab.dirty() { "● " } else { "" },
            tab.path
                .as_ref()
                .map(|p| format!("{} — {}", tab.title(), p.display()))
                .unwrap_or_else(|| tab.title())
        );
        if self.title != title {
            unsafe {
                SetWindowTextW(self.w, wide(&title).as_ptr());
            }
            self.title = title;
        }
    }
    pub fn preview_later(&mut self) {
        if self.active().preview {
            unsafe {
                SetTimer(self.w, RENDER, 150, None);
            }
        }
    }
    pub fn render(&mut self) -> Res<()> {
        if !self.active().preview {
            return Ok(());
        }
        if self.preview.is_none() {
            let preview = unsafe { Editor::new(self.w)? };
            preview::setup(preview, dark());
            self.preview = Some(preview);
            self.layout();
        }
        preview::refresh(
            self.preview.unwrap(),
            self.ed(),
            self.active().lang == "HTML",
        )
    }
    fn pick_folder(&mut self) -> Res<bool> {
        if let Some(p) = dialogs::folder(self.w) {
            self.browse(p)?;
            Ok(true)
        } else {
            Ok(false)
        }
    }
    pub fn stop_search(&mut self) {
        if let Some((cancel, _)) = self.worker.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        self.results = None;
    }
    fn query(&self) -> search::Query {
        search::Query {
            find: chrome::get(self.ui.find),
            replace: chrome::get(self.ui.repl),
            case: self.case,
            word: self.word,
            regex: self.regex,
            preview_changes: self.mode == 4,
        }
    }
    fn search_bar(&mut self, mode: usize) -> Res<()> {
        if mode >= 3 && self.folder.is_none() && !self.pick_folder()? {
            return Ok(());
        }
        let ed = self.ed();
        if !self.regex && ed.query(SCI_GETSELECTIONS) == 1 {
            let n = ed.query(SCI_GETSELTEXT);
            if (1..=8192).contains(&n) {
                let mut buf = vec![0u8; n as usize + 1];
                ed.send(SCI_GETSELTEXT, 0, buf.as_mut_ptr() as isize);
                if let Ok(s) = std::str::from_utf8(&buf[..n as usize]) {
                    if !s.contains(['\r', '\n']) {
                        unsafe {
                            SetWindowTextW(self.ui.find, wide(s).as_ptr());
                        }
                    }
                }
            }
        }
        self.mode = mode;
        if mode < 3 {
            self.stop_search();
        }
        self.layout();
        unsafe {
            SetFocus(self.ui.find);
            SendMessageW(self.ui.find, EM_SETSEL, 0, -1);
        }
        Ok(())
    }
    fn scan(&mut self) -> Res<()> {
        if self.folder.is_none() && !self.pick_folder()? {
            return Ok(());
        }
        self.stop_search();
        self.layout();
        let q = self.query();
        q.pattern()?;
        let root = self.folder.clone().unwrap();
        let open = self.paths().iter().map(|p| files::key(p)).collect();
        let cancel = search::Cancel::default();
        let (tx, rx) = std::sync::mpsc::channel();
        self.worker = Some((cancel.clone(), rx));
        std::thread::spawn(move || {
            let _ = tx.send(search::folder(root, q, open, cancel));
        });
        self.notice = "Searching folder…".into();
        self.layout();
        unsafe {
            SetTimer(self.w, POLL, 100, None);
        }
        Ok(())
    }
    pub fn poll(&mut self) -> Res<()> {
        if let Some((_, rx)) = &self.worker {
            match rx.try_recv() {
                Ok(res) => {
                    self.worker = None;
                    let res = res?;
                    chrome::list_items(
                        self.ui.results,
                        res.rows.iter().map(|r| r.description.clone()),
                    );
                    self.notice = format!("{} matches", res.rows.len());
                    self.results = Some(res);
                    self.layout();
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return Ok(()),
                _ => {
                    self.worker = None;
                    self.notice = "Search stopped".into();
                }
            }
        }
        unsafe {
            KillTimer(self.w, POLL);
        }
        Ok(())
    }
    fn apply(&mut self) -> Res<()> {
        let r = self.results.as_ref().ok_or("Preview the changes first.")?;
        if r.query != self.query() || self.folder.as_ref() != Some(&r.root) {
            return Err("The folder or search changed. Preview again.".into());
        }
        if r.plan.is_empty() || r.truncated || r.plan.len() > 500 {
            return Err("No eligible files, or too many results. Narrow the search.".into());
        }
        let mut message = format!(
            "Replace “{}” with “{}” in {} files under {}?\n\nBackups will be created beside the originals. Open files are skipped.\n\n",
            r.query.find,
            r.query.replace,
            r.plan.len(),
            r.root.display()
        );
        for file in r.plan.iter().take(10) {
            message += &format!("{}    ({} matches)\n", files::name(&file.path), file.count);
        }
        if r.plan.len() > 10 {
            message += &format!("…and {} more", r.plan.len() - 10);
        }
        if dialog(self.w, &message, MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING) == IDYES {
            let report = r.apply(&self.paths())?;
            dialog(self.w, &report, MB_OK | MB_ICONINFORMATION);
            self.stop_search();
            self.layout();
        }
        Ok(())
    }
    fn comment(&self) -> Res<()> {
        let ed = self.ed();
        let prefix = match self.active().lang {
            "Python" | "PowerShell" | "Shell" | "YAML" => "#",
            "SQL" => "--",
            "INI" => ";",
            _ => "//",
        };
        let start = ed.query(SCI_GETSELECTIONSTART) as usize;
        let end = ed.query(SCI_GETSELECTIONEND) as usize;
        let a = ed.send(SCI_LINEFROMPOSITION, start, 0) as usize;
        let b = ed.send(SCI_LINEFROMPOSITION, end.saturating_sub(1).max(start), 0) as usize;
        let text = ed.text()?;
        let ranges: Vec<_> = (a..=b)
            .map(|i| ed.send(SCI_GETLINEINDENTPOSITION, i, 0) as usize)
            .filter(|&i| i < text.len() && !text[i..].starts_with(['\r', '\n']))
            .collect();
        let remove = ranges.iter().all(|&i| text[i..].starts_with(prefix));
        ed.query(SCI_BEGINUNDOACTION);
        for i in ranges.into_iter().rev() {
            if remove {
                let e = i + prefix.len();
                ed.replace(i, e + text[e..].starts_with(' ') as usize, "");
            } else {
                ed.replace(i, i, &format!("{prefix} "));
            }
        }
        ed.query(SCI_ENDUNDOACTION);
        Ok(())
    }
    pub fn command(&mut self, id: usize) -> Res<()> {
        let ed = self.ed();
        self.notice.clear();
        if self.naming.is_some()
            && !matches!(
                id,
                NAME_OK | NAME_CANCEL | NEW_FILE | NEW_FOLDER | RENAME | TRASH
            )
        {
            self.naming = None;
            self.layout();
        }
        match id {
            NEW_FILE | NEW_FOLDER | RENAME | TRASH => self.start_tree_action(id)?,
            NAME_OK => self.finish_name()?,
            NAME_CANCEL => {
                self.naming = None;
                self.layout();
                unsafe {
                    SetFocus(self.ui.list);
                }
            }
            COMPARE => compare::choose(self.w)?,
            EXPLORER => explorer::toggle(self.w)?,
            REVERT => {
                if self.active().path.is_none() {
                    return Err("This tab has no file on disk.".into());
                }
                self.tabs[self.index].check_disk(true);
            }
            PIN => self.toggle_pin(),
            NEW => self.blank()?,
            NOTE => {
                self.blank()?;
                self.tabs[self.index].note = true;
                unsafe {
                    if IsIconic(self.w) != 0 {
                        ShowWindow(self.w, SW_RESTORE);
                    }
                    SetForegroundWindow(self.w);
                    SetFocus(self.ed().hwnd);
                }
                self.notice = "Quick Note     Ctrl+S to save as a file".into();
            }
            GLOBAL_NOTE => self.note_shortcut(!self.store.prefs.global_note)?,
            RESET_PANES => {
                let prefs = &mut self.store.prefs;
                prefs.folder_width = 226;
                prefs.preview_share = 500;
                prefs.result_height = 174;
                self.layout();
            }
            OPEN => {
                for p in dialogs::file(self.w, false, None)? {
                    self.open(&p, true)?;
                }
            }
            FOLDER => {
                self.pick_folder()?;
            }
            SAVE if self.active().path.as_deref().is_some_and(files::remote) => {
                self.queue_save()?
            }
            SAVE | SAVEAS => {
                self.save(id == SAVEAS)?;
            }
            SAVEALL => {
                self.save_all()?;
            }
            CLOSETAB => self.close_tab()?,
            QUIT => unsafe {
                PostMessageW(self.w, WM_CLOSE, 0, 0);
            },
            CLEARRECENT => self.store.prefs.recent.clear(),
            RECENT..=121 => {
                if let Some(f) = self.store.prefs.recent.get(id - RECENT).cloned() {
                    self.open(&f, true)?;
                }
            }
            UNDO..=SELECTALL => {
                ed.query(
                    [
                        SCI_UNDO,
                        SCI_REDO,
                        SCI_CUT,
                        SCI_COPY,
                        SCI_PASTE,
                        SCI_SELECTALL,
                    ][id - UNDO],
                );
            }
            MATCHES => ed.select_matches(),
            ADDMATCH => {
                if ed.query(SCI_GETSELECTIONEMPTY) != 0 {
                    let pos = ed.query(SCI_GETCURRENTPOS) as usize;
                    ed.select(
                        ed.send(SCI_WORDSTARTPOSITION, pos, 1) as usize,
                        ed.send(SCI_WORDENDPOSITION, pos, 1) as usize,
                    );
                } else {
                    ed.send(SCI_SETSEARCHFLAGS, 6, 0);
                    ed.send(SCI_SETTARGETRANGE, 0, ed.query(SCI_GETLENGTH));
                    ed.query(SCI_MULTIPLESELECTADDNEXT);
                    ed.query(SCI_SCROLLCARET);
                }
            }
            COMMENT => self.comment()?,
            DUPLICATE => {
                ed.query(SCI_LINEDUPLICATE);
            }
            GOTO => self.go_bar(),
            GO => {
                let n = chrome::get(self.ui.line).parse::<usize>().unwrap_or(0);
                if let Err(e) = ed.go_line(n) {
                    self.notice = e;
                } else {
                    self.command(HIDE)?;
                }
            }
            FOLD => {
                let mut line = ed.line();
                if ed.send(SCI_GETFOLDLEVEL, line, 0) & 0x2000 == 0 {
                    let parent = ed.send(SCI_GETFOLDPARENT, line, 0);
                    if parent >= 0 {
                        line = parent as usize;
                    }
                }
                ed.send(SCI_TOGGLEFOLD, line, 0);
            }
            FOLDALL | EXPANDALL => {
                ed.send(SCI_COLOURISE, 0, -1);
                ed.send(SCI_FOLDALL, (id == EXPANDALL) as usize, 0);
            }
            AUTOINDENT => {
                self.store.prefs.autoindent = !self.store.prefs.autoindent;
            }
            FIND..=REPLACEDIR => self.search_bar(id - FIND + 1)?,
            NEXT | PREV | REPLACE | ALL => {
                if self.query().find.is_empty() {
                    self.search_bar(1)?;
                } else {
                    self.notice = self.query().edit(ed, id)?;
                }
            }
            SCAN => self.scan()?,
            APPLY => self.apply()?,
            HIDE => {
                self.mode = 0;
                self.stop_search();
                self.layout();
                unsafe {
                    SetFocus(ed.hwnd);
                }
            }
            REGEX => {
                self.regex = !self.regex;
                if self.mode == 0 || self.mode == 5 {
                    self.search_bar(1)?;
                }
                self.notice = if self.regex {
                    "Regex on. Use $1 or ${name} in replacements.".into()
                } else {
                    "Literal search".into()
                };
            }
            CASE => self.case = !self.case,
            WORD => self.word = !self.word,
            SCOPE => {
                if self.mode >= 3 {
                    self.mode -= 2;
                    self.stop_search();
                } else if self.folder.is_some() || self.pick_folder()? {
                    self.mode += 2;
                }
                self.layout();
            }
            SIDEBAR => {
                if !self.side {
                    if let Some(path) = self.folder.clone() {
                        self.browse(path)?;
                    } else {
                        self.command(FOLLOW)?;
                    }
                } else {
                    self.side = !self.side;
                    self.layout();
                }
            }
            FOLLOW => {
                if let Some(p) = self
                    .active()
                    .path
                    .as_ref()
                    .and_then(|p| p.parent())
                    .map(Path::to_owned)
                {
                    self.browse(p)?;
                } else {
                    self.pick_folder()?;
                }
            }
            RELOAD => {
                if let Some(p) = self.folder.clone() {
                    self.browse(p)?;
                }
            }
            UP => {
                if let Some(p) = self
                    .folder
                    .as_ref()
                    .and_then(|p| p.parent())
                    .map(Path::to_owned)
                {
                    self.browse(p)?;
                }
            }
            PREVIEW => {
                self.tabs[self.index].preview = !self.active().preview;
                self.render()?;
                self.layout();
            }
            NEXTTAB | PREVTAB => self.switch(
                (self.index
                    + if id == NEXTTAB {
                        1
                    } else {
                        self.tabs.len() - 1
                    })
                    % self.tabs.len(),
            ),
            TABLIST => unsafe {
                let m = CreatePopupMenu();
                for (i, t) in self.tabs.iter().enumerate() {
                    AppendMenuW(
                        m,
                        MF_STRING,
                        TAB + i,
                        wide(t.title().replace('&', "&&")).as_ptr(),
                    );
                }
                let mut p: POINT = zeroed();
                GetCursorPos(&mut p);
                let chosen = TrackPopupMenu(m, TPM_RETURNCMD, p.x, p.y, 0, self.w, null()) as usize;
                DestroyMenu(m);
                if chosen >= TAB {
                    self.switch(chosen - TAB);
                }
            },
            ZOOMIN..=ZOOMRESET | THEME..=UPDATES => {
                let p = &mut self.store.prefs;
                match id {
                    THEME => p.dark = !p.dark,
                    CURRENT => p.current = !p.current,
                    SPACES => p.spaces = !p.spaces,
                    INDENT => p.indent = if p.indent == 2 { 4 } else { 2 },
                    TABS => p.tabs = !p.tabs,
                    RESTORE => p.restore = !p.restore,
                    UPDATES => p.updates = !p.updates,
                    ZOOMIN => p.zoom = (p.zoom + 1).min(22),
                    ZOOMOUT => p.zoom = (p.zoom - 1).max(-5),
                    _ => p.zoom = 0,
                }
                // Pure display changes must not recreate every lexer or
                // reparse a large preview when the user presses Ctrl++.
                if id == THEME {
                    DARK.set(p.dark);
                    self.ui.theme(self.w);
                    for t in &self.tabs {
                        t.apply(p)?;
                    }
                    if let Some(ed) = self.preview {
                        preview::setup(ed, dark());
                    }
                    self.preview_later();
                    self.layout();
                } else {
                    for t in &self.tabs {
                        match id {
                            ZOOMIN..=ZOOMRESET => {
                                t.ed.send(SCI_SETZOOM, p.zoom as usize, 0);
                                t.ed.resize_margin();
                            }
                            CURRENT => {
                                t.ed.send(SCI_SETCARETLINEVISIBLE, p.current as usize, 0);
                            }
                            SPACES => {
                                t.ed.send(SCI_SETVIEWWS, p.spaces as usize, 0);
                            }
                            INDENT => {
                                t.ed.send(SCI_SETTABWIDTH, p.indent, 0);
                            }
                            TABS => {
                                t.ed.send(SCI_SETUSETABS, p.tabs as usize, 0);
                            }
                            _ => {}
                        }
                    }
                }
                self.snapshot_later();
            }
            CHECK => updates::check(self.w, true),
            ABOUT => {
                dialog(
                    self.w,
                    concat!(
                        "MyTextEditor  ",
                        env!("CARGO_PKG_VERSION"),
                        "\nWindows x64  ·  Rust, Scintilla and Lexilla\n\nDouble-click to highlight matches. Click the markers beside the scrollbar to jump. Ctrl+Shift+L edits all matches.\n\nDrafts are saved as plain text in your local app data folder."
                    ),
                    MB_OK | MB_ICONINFORMATION,
                );
            }
            LIST => {
                let i = unsafe { SendMessageW(self.ui.list, LB_GETCURSEL, 0, 0) } as usize;
                self.open_row(i)?;
            }
            RESULTS => {
                let i = unsafe { SendMessageW(self.ui.results, LB_GETCURSEL, 0, 0) } as usize;
                if let Some(r) = self.results.as_ref().and_then(|r| r.rows.get(i)) {
                    let (p, pos, len) = (r.path.clone(), r.pos, r.len);
                    self.open(&p, true)?;
                    if let Some(view) = &mut self.tabs[self.index].disk.pending {
                        view.pos = pos;
                        view.selection = len;
                    } else {
                        self.ed().select(pos, pos + len);
                    }
                }
            }
            CLEARRESULTS => {
                self.stop_search();
                self.layout();
            }
            ENC..=206 => {
                let t = &mut self.tabs[self.index];
                if t.encoding != files::FORMATS[id - ENC] {
                    t.encoding = files::FORMATS[id - ENC].into();
                    t.forced = true;
                }
            }
            EOL..=212 => {
                ed.send(SCI_CONVERTEOLS, id - EOL, 0);
                ed.send(SCI_SETEOLMODE, id - EOL, 0);
            }
            TAB..TAB_CLOSE => self.switch(id - TAB),
            _ if id >= TAB_CLOSE && id - TAB_CLOSE < self.tabs.len() => {
                self.switch(id - TAB_CLOSE);
                self.close_tab()?;
            }
            _ => {}
        }
        self.update_indicators();
        self.snapshot_later();
        unsafe {
            InvalidateRect(self.w, null(), 0);
        }
        Ok(())
    }
}
