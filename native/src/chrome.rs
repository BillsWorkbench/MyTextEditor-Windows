use super::*;
use std::collections::{HashMap, HashSet};
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
pub fn px(w: HWND, n: i32) -> i32 {
    unsafe { (n * GetDpiForWindow(w) as i32 + 48) / 96 }
}
pub(super) fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}
pub(super) fn fill(dc: HDC, r: RECT, c: u32) {
    unsafe {
        SetDCBrushColor(dc, c);
        FillRect(dc, &r, GetStockObject(DC_BRUSH) as HBRUSH);
    }
}
pub(super) fn text(dc: HDC, r: RECT, caption: &str, color: u32, font: HFONT, center: bool) {
    unsafe {
        let mut r = r;
        let mut s = wide(caption);
        SetTextColor(dc, color);
        SetBkMode(dc, TRANSPARENT as i32);
        let old = SelectObject(dc, font);
        DrawTextW(
            dc,
            s.as_mut_ptr(),
            -1,
            &mut r,
            DT_SINGLELINE
                | DT_VCENTER
                | DT_END_ELLIPSIS
                | DT_NOPREFIX
                | if center { DT_CENTER } else { DT_LEFT },
        );
        SelectObject(dc, old);
    }
}
pub(super) fn font(w: HWND, name: &str, size: i32, weight: i32) -> HFONT {
    unsafe {
        CreateFontW(
            -px(w, size),
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            0,
            0,
            CLEARTYPE_QUALITY as u32,
            0,
            wide(name).as_ptr(),
        )
    }
}
pub struct Controls {
    pub line: HWND,
    pub name: HWND,
    pub find: HWND,
    pub repl: HWND,
    pub list: HWND,
    pub results: HWND,
    regular: HFONT,
    bold: HFONT,
    modified: HFONT,
    dirty_paths: HashSet<String>,
    rows: HashMap<String, usize>,
    icons: HFONT,
    pub zones: Vec<(RECT, usize)>,
    hover: Option<usize>,
    width: i32,
    height: i32,
    top: i32,
    side: i32,
    bottom: i32,
    split: i32,
}
pub fn palette() -> [u32; 6] {
    // chrome, active surface, text, muted, accent, separator (COLORREF)
    if dark() {
        [0x322a23, 0x261f1a, 0xf4ede5, 0xcabaaa, 0xffca83, 0x50463e]
    } else {
        [0xf8f5f1, 0xffffff, 0x392b1b, 0x786554, 0xb96113, 0xe8dfd6]
    }
}
pub fn get(w: HWND) -> String {
    unsafe {
        let mut s = vec![0u16; GetWindowTextLengthW(w) as usize + 1];
        let n = GetWindowTextW(w, s.as_mut_ptr(), s.len() as i32);
        String::from_utf16_lossy(&s[..n as usize])
    }
}
pub fn list_items(w: HWND, items: impl Iterator<Item = String>) {
    unsafe {
        SendMessageW(w, WM_SETREDRAW, 0, 0);
        SendMessageW(w, LB_RESETCONTENT, 0, 0);
        let n = items.size_hint().0;
        if n > 128 {
            SendMessageW(w, LB_INITSTORAGE, n, (n * 96) as isize);
        }
        let mut extent = 0;
        for s in items {
            extent = extent.max(s.chars().count().min(500) as usize * 9);
            SendMessageW(w, LB_ADDSTRING, 0, wide(&s).as_ptr() as isize);
        }
        SendMessageW(w, LB_SETHORIZONTALEXTENT, px(w, extent as i32) as usize, 0);
        SendMessageW(w, WM_SETREDRAW, 1, 0);
        InvalidateRect(w, null(), 1);
    }
}
// Native list boxes can request a repaint during layout, while APP is borrowed.
// The list owns its labels and each modified row carries its font handle.
pub fn draw_folder_item(item: &DRAWITEMSTRUCT) {
    unsafe {
        let dc = item.hDC;
        let [_, page, ink, ..] = palette();
        let (bg, fg) = if item.itemState & ODS_SELECTED != 0 {
            (
                GetSysColor(COLOR_HIGHLIGHT),
                GetSysColor(COLOR_HIGHLIGHTTEXT),
            )
        } else {
            (page, ink)
        };
        let saved = SaveDC(dc);
        fill(dc, item.rcItem, bg);
        if item.itemID != u32::MAX {
            let row = item.itemID as usize;
            let list = item.hwndItem;
            let len = SendMessageW(list, LB_GETTEXTLEN, row, 0);
            if len >= 0 {
                let mut label = vec![0u16; len as usize + 1];
                SendMessageW(list, LB_GETTEXT, row, label.as_mut_ptr() as isize);
                let face = if item.itemData != 0 {
                    item.itemData as HFONT
                } else {
                    SendMessageW(list, WM_GETFONT, 0, 0) as HFONT
                };
                SelectObject(dc, face);
                SetTextColor(dc, fg);
                SetBkMode(dc, TRANSPARENT as i32);
                let mut bounds = item.rcItem;
                DrawTextW(
                    dc,
                    label.as_mut_ptr(),
                    -1,
                    &mut bounds,
                    DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
                );
            }
        }
        if item.itemState & (ODS_FOCUS | ODS_NOFOCUSRECT) == ODS_FOCUS {
            DrawFocusRect(dc, &item.rcItem);
        }
        RestoreDC(dc, saved);
    }
}
pub fn place(w: HWND, r: RECT, show: bool) {
    unsafe {
        if show {
            MoveWindow(
                w,
                r.left,
                r.top,
                (r.right - r.left).max(0),
                (r.bottom - r.top).max(0),
                1,
            );
            ShowWindow(w, SW_SHOWNA);
        } else {
            ShowWindow(w, SW_HIDE);
        }
    }
}
impl Controls {
    pub fn new(w: HWND) -> Res<Self> {
        unsafe {
            let regular = font(w, "Segoe UI", 14, 400);
            let bold = font(w, "Segoe UI", 14, 600);
            let icons = font(w, "Segoe MDL2 Assets", 16, 400);
            let child = |class: &str, style: u32, id: usize| -> Res<HWND> {
                let h = CreateWindowExW(
                    0,
                    wide(class).as_ptr(),
                    null(),
                    WS_CHILD | WS_TABSTOP | style,
                    0,
                    0,
                    1,
                    1,
                    w,
                    id as HMENU,
                    GetModuleHandleW(null()),
                    null(),
                );
                if h.is_null() {
                    return Err(format!("Could not create {class}"));
                }
                SendMessageW(h, WM_SETFONT, regular as usize, 0);
                Ok(h)
            };
            let liststyle = WS_VSCROLL | WS_HSCROLL | (LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32;
            let list = child(
                "LISTBOX",
                liststyle | (LBS_OWNERDRAWFIXED | LBS_HASSTRINGS) as u32,
                LIST,
            )?;
            SendMessageW(list, LB_SETITEMHEIGHT, 0, px(w, 20) as isize);
            let results = child("LISTBOX", liststyle, RESULTS)?;
            let line = child("EDIT", (ES_NUMBER | ES_AUTOHSCROLL) as u32, 187)?;
            let name = child("EDIT", ES_AUTOHSCROLL as u32, 188)?;
            SendMessageW(name, EM_SETLIMITTEXT, 255, 0);
            let find = child("EDIT", ES_AUTOHSCROLL as u32, INPUT)?;
            let repl = child("EDIT", ES_AUTOHSCROLL as u32, OUTPUT)?;
            for (h, s) in [(find, "Find"), (repl, "Replace with")] {
                SendMessageW(h, EM_SETCUEBANNER, 1, wide(s).as_ptr() as isize);
                SendMessageW(h, EM_SETLIMITTEXT, 8192, 0);
            }
            Ok(Self {
                line,
                name,
                find,
                repl,
                list,
                results,
                regular,
                bold,
                modified: font(w, "Segoe UI", 14, 700),
                dirty_paths: HashSet::new(),
                rows: HashMap::new(),
                icons,
                zones: vec![],
                hover: None,
                width: 0,
                height: 0,
                top: 0,
                side: 0,
                bottom: 0,
                split: 0,
            })
        }
    }
    pub fn folder_items(&mut self, labels: Vec<String>, entries: &[PathBuf], tabs: &[Tab]) {
        self.dirty_paths.clear();
        self.rows = entries
            .iter()
            .enumerate()
            .map(|(i, p)| (files::key(p), i))
            .collect();
        list_items(self.list, labels.into_iter());
        self.sync_modified(entries, tabs);
    }
    pub fn sync_modified(&mut self, entries: &[PathBuf], tabs: &[Tab]) {
        if entries.is_empty() {
            return;
        }
        let dirty: HashSet<_> = tabs
            .iter()
            .filter(|t| t.dirty())
            .filter_map(|t| t.path.as_deref().map(files::key))
            .collect();
        if dirty == self.dirty_paths {
            return;
        }
        // Keep selection and scroll position intact. Never re-read the directory on edits.
        for key in dirty.symmetric_difference(&self.dirty_paths) {
            let modified = dirty.contains(key);
            if let Some(&index) = self.rows.get(key) {
                unsafe {
                    SendMessageW(
                        self.list,
                        LB_SETITEMDATA,
                        index,
                        if modified { self.modified as isize } else { 0 },
                    );
                    let mut row: RECT = zeroed();
                    if SendMessageW(
                        self.list,
                        LB_GETITEMRECT,
                        index,
                        (&mut row as *mut RECT) as isize,
                    ) != LB_ERR as isize
                    {
                        InvalidateRect(self.list, &row, 0);
                    }
                }
            }
        }
        self.dirty_paths = dirty;
    }
    pub fn rescale(&mut self, w: HWND) {
        // Swap fonts only after the native list and its owner-drawn items
        // have stopped referring to the old handles.
        let old = [self.regular, self.bold, self.modified, self.icons];
        self.regular = font(w, "Segoe UI", 14, 400);
        self.bold = font(w, "Segoe UI", 14, 600);
        self.modified = font(w, "Segoe UI", 14, 700);
        self.icons = font(w, "Segoe MDL2 Assets", 16, 400);
        unsafe {
            for h in [
                self.list,
                self.results,
                self.line,
                self.find,
                self.repl,
                self.name,
            ] {
                SendMessageW(h, WM_SETFONT, self.regular as usize, 0);
                InvalidateRect(h, null(), 1);
            }
            SendMessageW(self.list, LB_SETITEMHEIGHT, 0, px(w, 20) as isize);
            SendMessageW(self.results, LB_SETITEMHEIGHT, 0, px(w, 20) as isize);
            for key in &self.dirty_paths {
                if let Some(&row) = self.rows.get(key) {
                    SendMessageW(self.list, LB_SETITEMDATA, row, self.modified as isize);
                }
            }
            for f in old {
                DeleteObject(f);
            }
        }
    }
    pub fn theme(&mut self, w: HWND) {
        unsafe {
            let val = dark() as i32;
            DwmSetWindowAttribute(w, 20, (&val as *const i32).cast(), 4);
            for h in [
                self.list,
                self.results,
                self.find,
                self.repl,
                self.line,
                self.name,
            ] {
                InvalidateRect(h, null(), 1);
            }
        }
    }
    pub fn hover(&mut self, w: HWND, point: Option<POINT>) {
        let next = point.and_then(|pt| self.hit(pt));
        if self.hover == next {
            return;
        }
        unsafe {
            if next.is_some() && self.hover.is_none() {
                let mut track = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: w,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut track);
            }
            self.hover = next;
            InvalidateRect(w, null(), 0);
        }
    }
    pub fn hit(&self, p: POINT) -> Option<usize> {
        self.zones
            .iter()
            .find(|(r, _)| p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom)
            .map(|v| v.1)
    }
}
impl Drop for Controls {
    fn drop(&mut self) {
        unsafe {
            for h in [self.regular, self.bold, self.modified, self.icons] {
                DeleteObject(h);
            }
        }
    }
}
#[derive(Clone, Copy, PartialEq)]
pub enum Divider {
    Tree,
    Preview,
    Results,
}
impl Divider {
    pub fn cursor(self) -> *const u16 {
        if self == Self::Results {
            IDC_SIZENS
        } else {
            IDC_SIZEWE
        }
    }
}
impl App {
    pub fn divider_at(&self, pt: POINT) -> Option<Divider> {
        let c = &self.ui;
        let pad = px(self.w, 6);
        if self.results.is_some() && (c.bottom..c.bottom + pad).contains(&pt.y) {
            return Some(Divider::Results);
        }
        if !(c.top..c.bottom).contains(&pt.y) {
            return None;
        }
        if c.side > 0 && (c.side - pad..c.side).contains(&pt.x) {
            return Some(Divider::Tree);
        }
        let edge = c.width - c.split;
        if c.split > 0 && (edge..edge + pad).contains(&pt.x) {
            return Some(Divider::Preview);
        }
        None
    }
    pub fn resize_pane(&mut self, divider: Divider, pt: POINT) {
        let c = &self.ui;
        let p = |n| px(self.w, n);
        let dip = |n: i32| n * 100 / p(100).max(1);
        let prefs = &mut self.store.prefs;
        match divider {
            Divider::Tree => prefs.folder_width = dip(pt.x + p(3)).clamp(144, 2000),
            Divider::Preview => {
                prefs.preview_share =
                    ((c.width - pt.x + p(3)) * 1000 / (c.width - c.side).max(1)).clamp(100, 900)
            }
            Divider::Results => prefs.result_height = dip(c.height - pt.y - p(24)).clamp(80, 2000),
        }
        self.layout();
    }
    pub fn layout(&mut self) {
        if self.tabs.is_empty() {
            return;
        }
        let p = |n| px(self.w, n);
        let mut r: RECT = unsafe { zeroed() };
        unsafe {
            GetClientRect(self.w, &mut r);
        }
        let w = r.right;
        let h = r.bottom;
        let has_results = self.results.is_some();
        let prefs = &self.store.prefs;
        let side = if self.side {
            p(prefs.folder_width).min((w - p(350)).max(0))
        } else {
            0
        };
        let rows = if self.naming.is_some() {
            1
        } else {
            match self.mode {
                0 => 0,
                1 | 3 | 5 => 1,
                _ => 2,
            }
        };
        let top = p(40 + rows * 36);
        let bottom = h
            - p(27)
            - if has_results {
                p(prefs.result_height).min((h - top - p(95)).max(0))
            } else {
                0
            };
        let split = if self.active().preview {
            ((w - side) * prefs.preview_share / 1000)
                .max(p(160))
                .min((w - side - p(175)).max(0))
        } else {
            0
        };
        let ed = self.ed();
        let c = &mut self.ui;
        c.hover = None;
        c.width = w;
        c.height = h;
        c.top = top;
        c.side = side;
        c.bottom = bottom;
        c.split = split;
        place(
            c.list,
            rect(p(6), top, side - p(12), bottom - top),
            self.side,
        );
        place(
            c.results,
            rect(p(8), bottom + p(30), w - p(16), h - bottom - p(57)),
            has_results,
        );
        let field = (w - p(if self.mode == 5 { 354 } else { 405 })).max(p(70));
        place(
            c.name,
            rect(p(106), p(49), w - p(294), p(21)),
            self.naming.is_some(),
        );
        place(
            c.line,
            rect(p(62), p(49), field - p(46), p(21)),
            self.mode == 5,
        );
        place(
            c.find,
            rect(p(62), p(49), field - p(46), p(21)),
            (1..=4).contains(&self.mode),
        );
        place(c.repl, rect(p(62), p(85), field - p(46), p(21)), rows > 1);
        place(
            ed.hwnd,
            rect(
                side,
                top,
                w - side - split - occurrences::width(self.w),
                bottom - top,
            ),
            true,
        );
        if let Some(preview) = self.preview {
            place(
                preview.hwnd,
                rect(w - split + p(6), top, split - p(6), bottom - top),
                split > 0,
            );
        }
        unsafe {
            InvalidateRect(self.w, null(), 0);
        }
        occurrences::schedule(self.w, false);
    }

    pub fn paint(&mut self, dc: HDC) {
        if self.tabs.is_empty() {
            return;
        }
        let p = |n| px(self.w, n);
        let [base, page, ink, dim, accent, border] = palette();
        let c = &mut self.ui;
        let (w, h, side, top, bottom) = (c.width, c.height, c.side, c.top, c.bottom);
        let row = p(40);
        c.zones.clear();
        fill(dc, rect(0, 0, w, h), base);
        fill(dc, rect(0, top - p(1), w, p(1)), border);
        let mut button = |r: RECT, id: usize, label: &str, hilite: bool, icon: bool| {
            c.zones.push((r, id));
            if hilite {
                fill(dc, r, if dark() { 0x60422a } else { 0xfde9d6 });
            }
            if c.hover == Some(id) {
                if id >= TAB_CLOSE || matches!(id, HIDE | SIDEBAR | CLEARRESULTS) {
                    fill(dc, r, if dark() { 0x363678 } else { 0xdcdcfc });
                } else {
                    fill(
                        dc,
                        rect(r.left, r.bottom - p(2), r.right - r.left, p(2)),
                        accent,
                    );
                }
            }
            text(
                dc,
                r,
                label,
                if hilite { accent } else { ink },
                if icon { c.icons } else { c.regular },
                true,
            );
        };
        let split = c.split;
        let grip = |x: i32, which: Divider| {
            let color = if self.resizing == Some(which) {
                accent
            } else {
                border
            };
            fill(dc, rect(x, top, p(6), bottom - top), base);
            fill(dc, rect(x + p(2), top, p(1).max(1), bottom - top), color);
            fill(
                dc,
                rect(x + p(1), (top + bottom) / 2 - p(17), p(3), p(34)),
                if self.resizing == Some(which) {
                    accent
                } else {
                    dim
                },
            );
        };
        if split > 0 {
            grip(w - split, Divider::Preview);
        }
        let tools = if w >= p(620) && (split == 0 || split >= p(39) * 5) {
            5
        } else {
            2
        };
        let right = w - tools * p(39);
        for (i, (id, glyph, on)) in [
            (SAVE, "\u{e74e}", false),
            (FIND, "\u{e721}", self.mode != 0),
            (FOLDER, "\u{e8b7}", self.side),
            (PREVIEW, "\u{e89f}", self.tabs[self.index].preview),
            (THEME, if dark() { "\u{e706}" } else { "\u{e708}" }, false),
        ]
        .iter()
        .take(tools as usize)
        .enumerate()
        {
            button(
                rect(right + i as i32 * p(39), p(3), p(37), p(34)),
                *id,
                glyph,
                *on,
                true,
            );
        }
        let tab_space = right.min(w - split) - side;
        if split > 0 {
            fill(dc, rect(w - split, 0, 1, row), border);
            if right - (w - split) >= p(86) {
                text(
                    dc,
                    rect(w - split + p(12), 0, p(74), row),
                    "Preview",
                    dim,
                    c.regular,
                    false,
                );
            }
        }
        let overflow = self.tabs.len() > 1 && self.tabs.len() as i32 * p(115) > tab_space - p(44);
        let maxw = (tab_space - p(if overflow { 82 } else { 44 })).max(p(48));
        let capacity = (maxw / p(115)).max(1) as usize;
        // Reserve room for pinned tabs while keeping the active tab in view.
        let keep = self
            .tabs
            .iter()
            .take_while(|t| t.pinned)
            .count()
            .min(capacity.saturating_sub(1));
        let start = keep + (self.index + 1).saturating_sub(capacity);
        let visible = (0..keep).chain(start..self.tabs.len()).take(capacity);
        let tw = (maxw / (self.tabs.len().min(capacity) as i32)).min(p(204));
        let mut x = side + p(4);
        for i in visible {
            let t = &self.tabs[i];
            let selected = i == self.index;
            let r = rect(x, p(3), tw - p(2), row - p(3));
            if selected {
                fill(dc, r, page);
                fill(dc, rect(x, p(2), tw - p(2), p(3)), accent);
            } else {
                fill(dc, rect(x + tw - p(2), p(10), 1, row - p(20)), border);
            }
            if self.drag.is_some_and(|(from, to, _)| to == i && from != to) {
                let edge = if self.drag.unwrap().0 < i {
                    x + tw - p(4)
                } else {
                    x
                };
                fill(dc, rect(edge, p(4), p(3), row - p(6)), accent);
            }
            let label = format!(
                "{}{}{}",
                if t.pinned { "\u{25c6}  " } else { "" },
                if t.dirty() { "●  " } else { "" },
                t.title()
            );
            button(
                rect(x + tw - p(32), p(7), p(28), p(28)),
                TAB_CLOSE + i,
                "\u{e711}",
                false,
                true,
            );
            button(
                rect(x, p(4), tw - p(32), row - p(4)),
                TAB + i,
                "",
                false,
                false,
            );
            text(
                dc,
                rect(x + p(12), p(4), tw - p(43), row - p(4)),
                &label,
                if selected { ink } else { dim },
                if selected { c.bold } else { c.regular },
                false,
            );
            x += tw;
        }
        button(
            rect(x, p(2), p(38), row - p(4)),
            NEW,
            "\u{e710}",
            false,
            true,
        );
        if overflow {
            button(
                rect(x + p(38), p(2), p(38), row - p(4)),
                TABLIST,
                "\u{e70d}",
                false,
                true,
            );
        }
        if let Some(op) = &self.naming {
            let title = match op.id {
                NEW_FILE => "New file",
                NEW_FOLDER => "New folder",
                _ => "Rename",
            };
            fill(dc, rect(p(8), p(44), w - p(188), p(28)), page);
            fill(dc, rect(p(8), p(71), w - p(188), p(1)), accent);
            text(
                dc,
                rect(p(14), p(44), p(90), p(28)),
                title,
                dim,
                c.bold,
                false,
            );
            button(
                rect(w - p(174), p(44), p(83), p(28)),
                NAME_OK,
                if op.id == RENAME { "Rename" } else { "Create" },
                true,
                false,
            );
            button(
                rect(w - p(85), p(44), p(78), p(28)),
                NAME_CANCEL,
                "Cancel",
                false,
                false,
            );
        } else if self.mode == 5 {
            let field = (w - p(354)).max(p(70));
            fill(dc, rect(p(8), p(44), field + p(16), p(28)), page);
            fill(dc, rect(p(8), p(71), field + p(16), p(1)), accent);
            text(
                dc,
                rect(p(10), p(44), p(48), p(28)),
                "Line",
                dim,
                c.regular,
                true,
            );
            button(
                rect(p(32) + field, p(44), p(70), p(28)),
                GO,
                "Go",
                true,
                false,
            );
            text(
                dc,
                rect(p(114) + field, p(44), p(176), p(28)),
                &format!("1 to {}", self.tabs[self.index].ed.query(SCI_GETLINECOUNT)),
                dim,
                c.regular,
                false,
            );
            button(
                rect(w - p(38), p(44), p(32), p(28)),
                HIDE,
                "\u{e711}",
                false,
                true,
            );
        } else if self.mode != 0 {
            let field = (w - p(405)).max(p(70));
            let x = p(77) + field;
            button(
                rect(x - p(51), p(44), p(49), p(28)),
                REGEX,
                ".*",
                self.regex,
                false,
            );
            let directory = self.mode >= 3;
            for i in 0..if self.mode % 2 == 0 { 2 } else { 1 } {
                let y = p(44 + 36 * i);
                fill(dc, rect(p(8), y, field + p(16), p(28)), page);
                text(
                    dc,
                    rect(p(10), y, p(48), p(28)),
                    if i == 0 { "Find" } else { "With" },
                    dim,
                    c.regular,
                    true,
                );
                fill(dc, rect(p(8), y + p(27), field + p(16), p(1)), accent);
            }
            let y = p(44);
            button(rect(x, y, p(38), p(28)), CASE, "Aa", self.case, false);
            button(
                rect(x + p(40), y, p(65), p(28)),
                WORD,
                "Word",
                self.word,
                false,
            );
            button(
                rect(x + p(108), y, p(68), p(28)),
                SCOPE,
                "Folder",
                directory,
                false,
            );
            if directory {
                button(
                    rect(x + p(180), y, p(104), p(28)),
                    SCAN,
                    "Search",
                    true,
                    false,
                );
            } else {
                button(
                    rect(x + p(184), y, p(46), p(28)),
                    PREV,
                    "\u{e70e}",
                    false,
                    true,
                );
                button(
                    rect(x + p(233), y, p(46), p(28)),
                    NEXT,
                    "\u{e70d}",
                    true,
                    true,
                );
            }
            button(
                rect(w - p(38), y, p(32), p(28)),
                HIDE,
                "\u{e711}",
                false,
                true,
            );
            if self.mode % 2 == 0 {
                let y = p(80);
                if directory {
                    button(
                        rect(x, y, p(145), p(28)),
                        SCAN,
                        "Preview changes",
                        false,
                        false,
                    );
                    button(
                        rect(x + p(150), y, p(134), p(28)),
                        APPLY,
                        "Apply changes…",
                        true,
                        false,
                    );
                } else {
                    button(rect(x, y, p(112), p(28)), REPLACE, "Replace", false, false);
                    button(
                        rect(x + p(118), y, p(120), p(28)),
                        ALL,
                        "Replace all",
                        true,
                        false,
                    );
                }
            }
        }
        if self.side {
            fill(dc, rect(0, top, side, bottom - top), page);
            grip(side - p(6), Divider::Tree);
            fill(dc, rect(0, 0, side - 1, row - 1), page);
            fill(dc, rect(side - 1, 0, 1, row), border);
            let folder = self
                .folder
                .as_deref()
                .map(files::name)
                .unwrap_or_else(|| "Open folder".into());
            button(rect(p(3), p(3), p(30), p(34)), UP, "\u{e74a}", false, true);
            button(
                rect(p(34), p(3), side - p(100), p(34)),
                FOLDER,
                &folder,
                false,
                false,
            );
            button(
                rect(side - p(66), p(3), p(32), p(34)),
                RELOAD,
                "\u{e72c}",
                false,
                true,
            );
            button(
                rect(side - p(34), p(3), p(32), p(34)),
                SIDEBAR,
                "\u{e711}",
                false,
                true,
            );
        }
        if let Some(res) = &self.results {
            fill(dc, rect(0, bottom, w, p(1)), border);
            fill(
                dc,
                rect(w / 2 - p(18), bottom + p(1), p(36), p(3)),
                if self.resizing == Some(Divider::Results) {
                    accent
                } else {
                    dim
                },
            );
            let title = format!(
                "{} matches   ·   {} files eligible for changes   ·   {} skipped{}    —    Double-click a result to open",
                res.rows.len(),
                res.plan.len(),
                res.skipped,
                if res.truncated {
                    "   ·   Results limited"
                } else {
                    ""
                }
            );
            text(
                dc,
                rect(p(14), bottom, w - p(60), p(30)),
                &title,
                ink,
                c.bold,
                false,
            );
            button(
                rect(w - p(39), bottom, p(35), p(30)),
                CLEARRESULTS,
                "\u{e711}",
                false,
                true,
            );
        }
        let tab = &self.tabs[self.index];
        let ed = tab.ed;
        let pos = ed.query(SCI_GETCURRENTPOS) as usize;
        let line = ed.send(SCI_LINEFROMPOSITION, pos, 0) + 1;
        let col = ed.send(SCI_GETCOLUMN, pos, 0) + 1;
        let count = ed.query(SCI_GETSELECTIONS);
        let matches = occurrences::label(ed);
        let show_matches = matches.is_some();
        let summary = matches.unwrap_or_else(|| {
            if count > 1 {
                format!("{count} selections")
            } else {
                match ed.query(SCI_GETLINECOUNT) {
                    1 => "1 line".into(),
                    n => format!("{n} lines"),
                }
            }
        });
        let hint = c.hover.and_then(|id| {
            Some(
                match id {
                    SAVE => "Save   Ctrl+S",
                    FIND => "Find   Ctrl+F",
                    PREVIEW => "Live preview   Ctrl+Shift+V",
                    FOLDER => "Open folder   Ctrl+Shift+O",
                    THEME => "Switch theme   Ctrl+Shift+T",
                    UP => "Browse parent folder",
                    RELOAD => "Refresh folder",
                    SIDEBAR => "Hide folder browser   Ctrl+B",
                    NEW => "New tab   Ctrl+N",
                    TABLIST => "Show all tabs",
                    REGEX => "Use regular expressions. Replace groups with $1, $2 or $name.",
                    WORD => "Match whole words",
                    CASE => "Match case",
                    SCOPE => "Switch between file and folder search",
                    PREV => "Previous match   Shift+F3",
                    NEXT => "Next match   F3",
                    HIDE => "Close this bar   Esc",
                    SCAN if self.mode == 4 => "Preview replacements before changing files",
                    SCAN => "Search the folder   Enter",
                    REPLACE => "Replace the selected match   Enter",
                    ALL => "Replace all in this file   Ctrl+Z to undo",
                    APPLY => "Review changes and confirm before writing files",
                    GO => "Go to line   Enter",
                    CLEARRESULTS => "Close results",
                    NAME_CANCEL => "Cancel   Esc",
                    NAME_OK => "Confirm   Enter",
                    TAB..TAB_CLOSE => {
                        return self.tabs.get(id - TAB).map(|t| {
                            t.path
                                .as_ref()
                                .map(|p| p.display().to_string())
                                .unwrap_or_else(|| t.title())
                        });
                    }
                    TAB_CLOSE.. => {
                        return self
                            .tabs
                            .get(id - TAB_CLOSE)
                            .map(|t| format!("Close {}", t.title()));
                    }
                    _ => return None,
                }
                .to_string(),
            )
        });
        let left = if tab.disk.saving.is_some() {
            "Saving to network...".into()
        } else if tab.disk.offline {
            "File unavailable. Retry with Ctrl+Shift+R".into()
        } else if tab.disk.pending.is_some() {
            "Opening network path...".into()
        } else if self.notice.starts_with("Recovery failed") {
            self.notice.clone()
        } else if let Some(hint) = hint {
            hint
        } else if self.naming.is_some() {
            self.notice.clone()
        } else if show_matches || self.notice.is_empty() {
            format!("Ln {line}, Col {col}     ·     {summary}")
        } else {
            self.notice.clone()
        };
        let eol = ["CRLF", "CR", "LF"][ed.query(SCI_GETEOLMODE).clamp(0, 2) as usize];
        let right = format!(
            "{}      {}      {}      {} pt",
            tab.lang,
            tab.encoding,
            eol,
            12 + ed.query(SCI_GETZOOM)
        );
        fill(dc, rect(0, h - p(27), w, 1), border);
        text(
            dc,
            rect(p(13), h - p(27), w - p(292), p(27)),
            &left,
            ink,
            c.regular,
            false,
        );
        text(
            dc,
            rect(w - p(283), h - p(27), p(280), p(27)),
            &right,
            dim,
            c.regular,
            true,
        );
        occurrences::paint(self.w, ed, dc);
    }
}
