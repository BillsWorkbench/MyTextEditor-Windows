//! Visual matches never add carets or modify Scintilla's search target.
use super::*;
use std::{cell::RefCell, time::Duration};

const INDICATOR: usize = 8; // first application indicator
pub const SCAN_TIMER: usize = 72;
pub const REFRESH: u32 = WM_APP + 2;
thread_local! {
    static MATCHES: RefCell<Matches> = RefCell::default();
    static MATE: Cell<Option<usize>> = const { Cell::new(None) };
    static DIRTY: Cell<bool> = const { Cell::new(false) };
    static PENDING: Cell<bool> = const { Cell::new(false) };
}

pub fn configure(ed: Editor) {
    ed.send(SCI_SETMODEVENTMASK, 3, 0); // inserts and deletes, not indicator updates
    ed.send(SCI_INDICSETSTYLE, INDICATOR, 8); // INDIC_STRAIGHTBOX
    ed.send(SCI_INDICSETFORE, INDICATOR, 0x00baff);
    ed.send(SCI_INDICSETUNDER, INDICATOR, 1);
    ed.send(SCI_INDICSETALPHA, INDICATOR, 120);
    ed.send(SCI_INDICSETOUTLINEALPHA, INDICATOR, 235);
}

#[repr(C)]
struct Find {
    range: [isize; 2],
    text: *const u8,
    found: [isize; 2],
}

#[derive(PartialEq)]
struct Query {
    text: Vec<u8>, // NUL terminated
    flags: usize,
}

impl Query {
    fn read(ed: Editor, start: isize, end: isize) -> Option<Self> {
        // Bound the work for Select All. A stream selection may span lines.
        if !(1..=65536).contains(&(end - start)) || ed.query(SCI_GETSELECTIONMODE) != 0 {
            return None;
        }
        let mut text = ed.range(start as usize, end as usize);
        if text.len() != (end - start) as usize {
            return None;
        }
        text.push(0);
        let value = std::str::from_utf8(&text[..text.len() - 1]).ok()?;
        if value.trim().is_empty() || value.contains('\0') {
            return None;
        }
        let word = ed.send(SCI_ISRANGEWORD, start as usize, end) != 0
            && ed.send(SCI_WORDENDPOSITION, start as usize, 1) == end;
        Some(Self {
            text,
            flags: if word { 6 } else { 4 },
        }) // match case, whole words when selected
    }

    fn len(&self) -> isize {
        self.text.len() as isize - 1
    }

    fn find(&self, ed: Editor, start: isize, end: isize) -> Option<isize> {
        let mut f = Find {
            range: [start, end],
            text: self.text.as_ptr(),
            found: [0, 0],
        };
        let pos = ed.send(SCI_FINDTEXTFULL, self.flags, (&mut f as *mut Find) as isize);
        (pos >= start).then_some(pos)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Hit {
    pos: isize,
    line: isize,
}

#[derive(Default)]
struct Matches {
    selection: Option<(isize, isize)>,
    query: Option<Query>,
    hits: Vec<Hit>,
    next: isize,
    length: isize,
    lines: isize,
    viewport: Option<(isize, isize, isize, i32, isize)>,
}

impl Matches {
    fn select(&mut self, ed: Editor, dirty: bool) -> bool {
        let selection = (ed.query(SCI_GETSELECTIONS) == 1 && ed.query(SCI_GETSELECTIONEMPTY) == 0)
            .then(|| {
                (
                    ed.query(SCI_GETSELECTIONSTART),
                    ed.query(SCI_GETSELECTIONEND),
                )
            });
        if self.selection == selection && (!dirty || selection.is_none()) {
            return false;
        }
        let query = selection.and_then(|(start, end)| Query::read(ed, start, end));
        self.selection = selection;
        self.viewport = None;
        if dirty || query != self.query {
            self.query = query;
            self.next = 0;
            self.hits.clear();
            self.length = ed.query(SCI_GETLENGTH);
            self.lines = ed.query(SCI_GETLINECOUNT);
        }
        true
    }

    // Keep the UI responsive even for a short word in a very large document.
    // Search a little past each chunk so a word crossing its boundary is found.
    fn scan(&mut self, ed: Editor) -> bool {
        let Some(q) = &self.query else { return false };
        let start = Instant::now();
        let mut operations = 0;
        while self.next < self.length {
            let stop = (self.next + 256 * 1024).min(self.length);
            if let Some(pos) = q.find(ed, self.next, (stop + q.len() - 1).min(self.length)) {
                let line = ed.send(SCI_LINEFROMPOSITION, pos as usize, 0);
                self.hits.push(Hit { pos, line });
                self.next = pos + q.len();
            } else {
                self.next = stop;
            }
            operations += 1;
            if (operations % 256 == 0 || self.next == stop)
                && start.elapsed() >= Duration::from_millis(5)
            {
                break;
            }
        }
        self.next < self.length
    }

    // Paint only the visible page, independently of how far the scroll map has scanned.
    fn highlight(&mut self, ed: Editor) {
        let first = ed.query(SCI_GETFIRSTVISIBLELINE);
        let rows = ed.query(SCI_LINESONSCREEN) + 2;
        let mut bounds: RECT = unsafe { zeroed() };
        unsafe {
            GetClientRect(ed.hwnd, &mut bounds);
        }
        let last_visible = ed.send(SCI_DOCLINEFROMVISIBLE, (first + rows - 1) as usize, 0);
        let view = (
            first,
            rows,
            ed.query(SCI_GETXOFFSET),
            bounds.right,
            last_visible,
        );
        if self.viewport == Some(view) {
            return;
        }
        self.viewport = Some(view);
        ed.send(SCI_SETINDICATORCURRENT, INDICATOR, 0);
        ed.send(SCI_INDICATORCLEARRANGE, 0, ed.query(SCI_GETLENGTH));
        let Some(q) = &self.query else { return };
        for display in first..(first + rows).min(self.lines) {
            let line = ed.send(SCI_DOCLINEFROMVISIBLE, display as usize, 0);
            if line < 0 || line >= self.lines {
                break;
            }
            let mut pos = ed.send(SCI_POSITIONFROMLINE, line as usize, 0);
            let mut end = if line + 1 == self.lines {
                self.length
            } else {
                ed.send(SCI_POSITIONFROMLINE, (line + 1) as usize, 0)
            };
            // Avoid decorating millions of matches on one long, unwrapped line.
            if end - pos > 8192 {
                let y = (display - first) * ed.query(SCI_TEXTHEIGHT);
                let left = ed.send(SCI_POSITIONFROMPOINT, 0, y);
                let right = ed.send(SCI_POSITIONFROMPOINT, bounds.right.max(0) as usize, y);
                pos = pos.max(left - q.len());
                end = end.min(right + q.len());
            }
            // Include a selection crossing the top edge or extending beyond
            // this line. Each subsequent row searches only its own starts.
            if display == first && q.text.iter().any(|c| matches!(c, b'\n' | b'\r')) {
                pos = (pos - q.len() + 1).max(0);
            }
            let limit = (end + q.len() - 1).min(self.length);
            while pos < end {
                let Some(found) = q.find(ed, pos, limit) else {
                    break;
                };
                // Keep the mate's green brace style visible through the gold boxes.
                if self.selection.map(|s| s.0) != Some(found) && MATE.get() != Some(found as usize)
                {
                    ed.send(SCI_INDICATORFILLRANGE, found as usize, q.len());
                }
                pos = found + q.len();
            }
        }
    }

    fn label(&self) -> Option<String> {
        self.query.as_ref()?;
        let n = self.hits.len();
        if self.next < self.length {
            Some(format!("{n}+ matches"))
        } else if n == 1 {
            Some("1 match".into())
        } else {
            Some(format!("{n} matches"))
        }
    }

    // Repeated clicks on a single mark cycle through matches sharing that pixel.
    fn hit(&self, track: Track, y: i32) -> Option<Hit> {
        let center = |h: &Hit| track.y(h.line, self.lines);
        let i = self.hits.partition_point(|h| center(h) < y);
        let best = self.hits[i.saturating_sub(1)..(i + 1).min(self.hits.len())]
            .iter()
            .min_by_key(|h| (center(h) - y).abs())?;
        let row = center(best);
        if (row - y).abs() > track.radius + 3 {
            return None;
        }
        let first = self.hits.partition_point(|h| center(h) < row);
        if let Some((pos, _)) = self.selection {
            let next = self.hits.partition_point(|h| h.pos <= pos);
            if next > first && self.hits.get(next).is_some_and(|h| center(h) == row) {
                return Some(self.hits[next]);
            }
        }
        Some(self.hits[first])
    }
}

#[derive(Clone, Copy)]
struct Track {
    rect: RECT,
    radius: i32,
}
impl Track {
    fn new(w: HWND, ed: Editor) -> Self {
        unsafe {
            let mut rect: RECT = zeroed();
            let mut client: RECT = zeroed();
            GetClientRect(w, &mut rect);
            GetClientRect(ed.hwnd, &mut client);
            let mut edge: RECT = zeroed();
            GetWindowRect(ed.hwnd, &mut edge);
            let mut pt = POINT {
                x: edge.right,
                y: edge.top,
            };
            ScreenToClient(w, &mut pt);
            rect.left = pt.x;
            rect.right = pt.x + width(w);
            rect.top = pt.y;
            rect.bottom = pt.y + client.bottom;
            Self {
                rect,
                radius: (width(w) / 7).max(1),
            }
        }
    }
    fn y(self, line: isize, lines: isize) -> i32 {
        let pad = self.radius + 2;
        self.rect.top
            + pad
            + (line * (self.rect.bottom - self.rect.top - 2 * pad).max(0) as isize
                / (lines - 1).max(1)) as i32
    }
    unsafe fn draw(self, dc: HDC, bottom: i32, m: &Matches) {
        unsafe {
            let fill = |rect: RECT, color: u32| {
                SetDCBrushColor(dc, color);
                FillRect(dc, &rect, GetStockObject(DC_BRUSH) as HBRUSH);
            };
            // WS_CLIPCHILDREN clips the status bar below this strip.
            let mut rect = self.rect;
            rect.bottom = bottom;
            fill(rect, if crate::dark() { 0x302820 } else { 0xf8f5f2 });
            rect.left += 1;
            rect.right -= 1;
            let mut i = 0;
            while i < m.hits.len() {
                let y = self.y(m.hits[i].line, m.lines);
                rect.top = y - self.radius;
                rect.bottom = y + self.radius + 1;
                fill(rect, 0x009ee6);
                i += 1;
                if i < m.hits.len() && self.y(m.hits[i].line, m.lines) == y {
                    i += m.hits[i..].partition_point(|h| self.y(h.line, m.lines) == y);
                }
            }
            if let Some((pos, _)) = m.selection {
                if let Ok(idx) = m.hits.binary_search_by_key(&pos, |h| h.pos) {
                    let y = self.y(m.hits[idx].line, m.lines);
                    rect.top = y - self.radius - 1;
                    rect.bottom = y + self.radius + 2;
                    fill(rect, 0xba6621);
                }
            }
        }
    }
}

pub fn width(w: HWND) -> i32 {
    unsafe { (14 * GetDpiForWindow(w) as i32 / 96).max(10) }
}
pub fn label(ed: Editor) -> Option<String> {
    if let Some(at) = MATE.get().filter(|_| !DIRTY.get()) {
        let line = ed.send(SCI_LINEFROMPOSITION, at, 0) + 1;
        let col = ed.send(SCI_GETCOLUMN, at, 0) + 1;
        return Some(format!("Match at Ln {line}, Col {col}"));
    }
    MATCHES.with_borrow(|m| m.label())
}
pub fn schedule(w: HWND, dirty: bool) {
    if dirty {
        DIRTY.set(true);
    }
    if !PENDING.replace(true) {
        unsafe {
            if PostMessageW(w, REFRESH, 0, 0) == 0 {
                PENDING.set(false);
            }
        }
    }
}

pub fn dequeued() {
    PENDING.set(false);
}

pub fn refresh(w: HWND, ed: Editor, timer: bool) {
    if !timer {
        ed.resize_margin();
        MATE.set(ed.show_braces());
    }
    let dirty = DIRTY.replace(false);
    let (changed, more) = MATCHES.with_borrow_mut(|m| {
        let changed = m.select(ed, dirty);
        if changed || m.query.is_some() {
            m.highlight(ed);
        }
        let work = changed || timer;
        (work, work && m.scan(ed))
    });
    if changed {
        unsafe {
            if more {
                SetTimer(w, SCAN_TIMER, 10, None);
            } else {
                KillTimer(w, SCAN_TIMER);
            }
            InvalidateRect(w, &Track::new(w, ed).rect, 0);
        }
    }
}

pub fn paint(w: HWND, ed: Editor, dc: HDC) {
    unsafe {
        let track = Track::new(w, ed);
        MATCHES.with_borrow(|m| track.draw(dc, track.rect.bottom, m));
    }
}

pub fn point(w: HWND, ed: Editor, p: POINT, jump: bool) -> bool {
    let track = Track::new(w, ed);
    if p.x < track.rect.left
        || p.x >= track.rect.right
        || p.y < track.rect.top
        || p.y >= track.rect.bottom
        || DIRTY.get()
    {
        return false;
    }
    let Some((hit, len)) =
        MATCHES.with_borrow(|m| Some((m.hit(track, p.y)?, m.query.as_ref()?.len())))
    else {
        return false;
    };
    if jump {
        ed.send(SCI_ENSUREVISIBLE, hit.line as usize, 0);
        ed.send(SCI_SETSEL, hit.pos as usize, hit.pos + len);
        let top = (ed.send(SCI_VISIBLEFROMDOCLINE, hit.line as usize, 0)
            - ed.query(SCI_LINESONSCREEN) / 2)
            .max(0);
        ed.send(SCI_SETFIRSTVISIBLELINE, top as usize, 0);
        unsafe {
            SetFocus(ed.hwnd);
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor_test(run: impl FnOnce(Editor)) {
        unsafe {
            let parent = CreateWindowExW(
                0,
                wide("STATIC").as_ptr(),
                null(),
                WS_POPUP,
                0,
                0,
                700,
                450,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            assert!(!parent.is_null());
            let ed = Editor::new(parent).unwrap();
            MoveWindow(ed.hwnd, 0, 0, 680, 420, 0);
            run(ed);
            DestroyWindow(parent);
        }
    }
    fn scan(ed: Editor, text: &str, start: usize, len: isize) -> Matches {
        let buf = std::ffi::CString::new(text).unwrap();
        ed.send(SCI_SETTEXT, 0, buf.as_ptr() as isize);
        ed.send(SCI_SETSAVEPOINT, 0, 0);
        ed.send(SCI_SETSEL, start, start as isize + len);
        let mut m = Matches::default();
        assert!(m.select(ed, true));
        while m.scan(ed) {}
        m.highlight(ed);
        m
    }

    #[test]
    fn visual_matches_are_not_carets() {
        editor_test(|ed| {
            let mut m = scan(ed, "alpha Alpha alphabet alpha_2\r\nalpha alpha", 0, 5);
            assert_eq!(m.label().as_deref(), Some("3 matches"));
            assert_eq!(ed.query(SCI_GETSELECTIONS), 1);
            assert_eq!(ed.query(SCI_GETMODIFY), 0);
            assert_eq!(ed.send(SCI_INDICATORVALUEAT, INDICATOR, 0), 0);
            let other = m.hits[1].pos;
            assert_ne!(ed.send(SCI_INDICATORVALUEAT, INDICATOR, other), 0);
            ed.select_matches();
            assert_eq!(ed.query(SCI_GETSELECTIONS), 3);
            assert!(m.select(ed, false));
            m.highlight(ed);
            assert!(m.hits.is_empty());
            assert_eq!(ed.send(SCI_INDICATORVALUEAT, INDICATOR, other), 0);
        });
    }

    #[test]
    fn native_double_click_and_drag_selection() {
        editor_test(|ed| unsafe {
            ed.initial_text("alpha + alpha\nbeta\nalpha\nbeta").unwrap();
            let x = ed.send(SCI_POINTXFROMPOSITION, 0, 2);
            let y = ed.send(SCI_POINTYFROMPOSITION, 0, 2) + 5;
            let point = x | (y << 16);
            // Scintilla tracks two button presses itself without CS_DBLCLKS.
            for msg in [WM_LBUTTONDOWN, WM_LBUTTONUP, WM_LBUTTONDOWN, WM_LBUTTONUP] {
                SendMessageW(ed.hwnd, msg, usize::from(msg != WM_LBUTTONUP), point);
            }
            assert_eq!(
                (
                    ed.query(SCI_GETSELECTIONSTART),
                    ed.query(SCI_GETSELECTIONEND)
                ),
                (0, 5)
            );
            let mut m = Matches::default();
            assert!(m.select(ed, true));
            while m.scan(ed) {}
            m.highlight(ed);
            assert_eq!(m.label().as_deref(), Some("3 matches"));
            assert_ne!(ed.send(SCI_INDICATORVALUEAT, INDICATOR, 8), 0);
            ed.select(8, 18);
            assert!(m.select(ed, false));
            while m.scan(ed) {}
            m.highlight(ed);
            assert_eq!(m.label().as_deref(), Some("2 matches"));
            assert_ne!(ed.send(SCI_INDICATORVALUEAT, INDICATOR, 19), 0);
            assert_eq!(ed.query(SCI_GETSELECTIONS), 1);
            let phrase = scan(ed, "a + b\nxa + by", 0, 5);
            assert_eq!(phrase.hits.len(), 2);
        });
    }

    #[test]
    fn pair_input_matching_and_undo() {
        editor_test(|ed| {
            let type_char = |c: u8| ed.type_pair(c as usize, Some(Path::new("unknown.xyz")));
            for pair in ["()", "[]", "{}", "<>", "\"\"", "''"] {
                ed.initial_text("").unwrap();
                let bytes = pair.as_bytes();
                assert!(type_char(bytes[0]));
                assert_eq!(ed.text().unwrap(), pair);
                assert_eq!(ed.query(SCI_GETCURRENTPOS), 1);
                assert_eq!(ed.braces(), Some((0, 1)), "{pair}");
                assert!(type_char(bytes[1]));
                assert_eq!(ed.text().unwrap(), pair);
                assert_eq!(ed.query(SCI_GETCURRENTPOS), 2);
                assert_eq!(ed.braces(), Some((1, 0)));
                ed.select(0, 1);
                assert_eq!(ed.braces(), Some((0, 1)));
                ed.select(2, 1);
                assert_eq!(ed.braces(), Some((1, 0)));
                ed.query(SCI_UNDO);
                assert_eq!(ed.text().unwrap(), "");
            }
            for file in ["note.txt", "a.Md", "b.TXT"] {
                assert!(!ed.type_pair(b'"' as usize, Some(Path::new(file))));
                assert!(!ed.type_pair(b'(' as usize, Some(Path::new(file))));
            }
            assert!(ed.type_pair(b'{' as usize, None));
            ed.initial_text("a a").unwrap();
            ed.select(0, 1);
            ed.select_matches();
            assert!(type_char(b'['));
            assert_eq!(ed.text().unwrap(), "[a] [a]");
            assert_eq!(ed.query(SCI_GETSELECTIONS), 2);
            assert_eq!(ed.send(SCI_GETSELECTIONNSTART, 1, 0), 5);
            ed.query(SCI_UNDO);
            assert_eq!(ed.text().unwrap(), "a a");
            ed.initial_text("\"a\\\"b\" + \"c\"").unwrap();
            ed.select(1, 1);
            assert_eq!(ed.braces(), Some((0, 5)));
            ed.select(3, 3);
            assert!(!type_char(b'"'));
            ed.select(10, 10);
            assert_eq!(ed.braces(), Some((9, 11)));
            ed.initial_text("\"a\nb\"").unwrap();
            ed.select(1, 1);
            assert_eq!(ed.braces(), Some((0, 4)));
            ed.select(5, 5);
            assert_eq!(ed.braces(), Some((4, 0)));
            ed.initial_text("((value))").unwrap();
            ed.select(0, 1);
            assert_eq!(ed.braces(), Some((0, 8)));
        });
    }
    #[test]
    fn adjacent_markers_and_same_line_cycle() {
        editor_test(|ed| {
            let mut m = scan(ed, "café café\n\nCafé\ncafé", 0, 5);
            let t = Track {
                rect: RECT {
                    left: 0,
                    top: 0,
                    right: 14,
                    bottom: 400,
                },
                radius: 2,
            };
            assert_eq!(m.hits.len(), 3);
            assert_eq!(m.hit(t, t.y(0, 4)).unwrap().pos, 6);
            m.selection = Some((6, 11));
            assert_eq!(m.hit(t, t.y(0, 4)).unwrap().pos, 0);
            assert_eq!(m.hit(t, t.y(3, 4)).unwrap().line, 3);
            assert!(m.hit(t, 200).is_none());
            ed.send(SCI_GOTOPOS, 0, 0);
            assert!(m.select(ed, false));
            assert!(m.label().is_none());
        });
    }

    #[test]
    fn dense_document_scroll_and_cancel() {
        editor_test(|ed| {
            let text = "def example(x):\n    # café\n    return x + 12\n".repeat(182362);
            let mut m = scan(ed, &text, 4, 7);
            assert_eq!(m.hits.len(), 182362);
            let last = *m.hits.last().unwrap();
            ed.send(SCI_SETFIRSTVISIBLELINE, (last.line - 12) as usize, 0);
            m.highlight(ed);
            assert_ne!(ed.send(SCI_INDICATORVALUEAT, INDICATOR, last.pos), 0);
            ed.send(SCI_SETSEL, 0, 3);
            m.select(ed, false);
            m.scan(ed);
            ed.send(SCI_GOTOPOS, 0, 0);
            m.select(ed, false);
            assert!(!m.scan(ed));
            assert!(m.hits.is_empty());
        });
    }

    #[test]
    fn scan_boundary_and_document_change() {
        editor_test(|ed| {
            let text = format!("alpha\n{}alpha\nalpha", " ".repeat(256 * 1024 - 2));
            let mut m = scan(ed, &text, 0, 5);
            assert_eq!(m.hits.len(), 3);
            assert_eq!(m.hits[1].pos, 256 * 1024 + 4);
            ed.send(SCI_SETTEXT, 0, c"bravo alpha".as_ptr() as isize);
            ed.send(SCI_SETSEL, 0, 5);
            assert!(m.select(ed, true));
            while m.scan(ed) {}
            assert_eq!(m.label().as_deref(), Some("1 match"));
        });
    }
}
