//! Modeless read-only comparison. Original line numbers are independent of
//! alignment rows, so an insertion never renumbers the other file.
use super::*;
use chrome::{fill, rect, text};
use std::collections::HashMap;

type Pair = (usize, usize);
#[derive(Debug, PartialEq)]
struct Row {
    line: [Option<usize>; 2],
    changed: bool,
}

// Patience diff. Strip common edges, then find an increasing sequence of
// lines unique on both sides. Use exact LCS for small repeated-line gaps.
fn anchors(a: &[&str], b: &[&str]) -> Vec<Pair> {
    let mut seen = HashMap::new();
    for (i, &s) in a.iter().enumerate() {
        seen.entry(s)
            .and_modify(|e: &mut Pair| e.0 = usize::MAX)
            .or_insert((i, 0));
    }
    for &s in b {
        if let Some(e) = seen.get_mut(s) {
            e.1 += 1;
        }
    }
    let mut nodes = Vec::new();
    let mut ends: Vec<usize> = Vec::new();
    for (j, &s) in b.iter().enumerate() {
        let Some(&(i, 1)) = seen.get(s) else { continue };
        if i == usize::MAX {
            continue;
        }
        let k = ends.partition_point(|&n| {
            let (x, _, _): (usize, usize, Option<usize>) = nodes[n];
            x < i
        });
        nodes.push((i, j, k.checked_sub(1).map(|p| ends[p])));
        if k == ends.len() {
            ends.push(nodes.len() - 1)
        } else {
            ends[k] = nodes.len() - 1;
        }
    }
    let mut matches = vec![];
    let mut n = ends.last().copied();
    while let Some(idx) = n {
        let (i, j, prev) = nodes[idx];
        matches.push((i, j));
        n = prev;
    }
    matches.reverse();
    matches
}

fn lcs(a: &[&str], b: &[&str]) -> Vec<Pair> {
    let width = b.len() + 1;
    let mut grid = vec![0u32; (a.len() + 1) * width];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            let p = i * width + j;
            grid[p] = if a[i] == b[j] {
                1 + grid[p + width + 1]
            } else {
                grid[p + 1].max(grid[p + width])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut matches = vec![];
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            matches.push((i, j));
            i += 1;
            j += 1;
        } else if grid[i * width + j + 1] > grid[(i + 1) * width + j] {
            j += 1;
        } else {
            i += 1;
        }
    }
    matches
}

fn align(mut a: &[&str], mut b: &[&str], (mut x, mut y): Pair, depth: u8, rows: &mut Vec<Row>) {
    let common = |i, j| Row {
        line: [Some(i), Some(j)],
        changed: false,
    };
    while !a.is_empty() && a.first() == b.first() {
        rows.push(common(x, y));
        x += 1;
        y += 1;
        a = &a[1..];
        b = &b[1..];
    }
    let mut tail = 0;
    while !a.is_empty() && a.last() == b.last() {
        tail += 1;
        a = &a[..a.len() - 1];
        b = &b[..b.len() - 1];
    }
    let pairs = if a.is_empty() || b.is_empty() {
        vec![]
    } else if a.len() * b.len() <= 250_000 {
        lcs(a, b)
    } else if depth < 12 {
        anchors(a, b)
    } else {
        vec![]
    };
    if pairs.is_empty() {
        // Bound memory and recursion even for huge, unrelated or repetitive inputs.
        for i in 0..a.len().max(b.len()) {
            rows.push(Row {
                line: [a.get(i).map(|_| x + i), b.get(i).map(|_| y + i)],
                changed: a.get(i) != b.get(i),
            });
        }
    } else {
        let (mut i, mut j) = (0, 0);
        for (u, v) in pairs {
            align(&a[i..u], &b[j..v], (x + i, y + j), depth + 1, rows);
            rows.push(common(x + u, y + v));
            i = u + 1;
            j = v + 1;
        }
        align(&a[i..], &b[j..], (x + i, y + j), depth + 1, rows);
    }
    for i in 0..tail {
        rows.push(common(x + a.len() + i, y + b.len() + i));
    }
}

pub fn choose(owner: HWND) -> Res<()> {
    let first = dialogs::pick(
        owner,
        false,
        None,
        Some("Choose the left file or select both files"),
    )?;
    let paths = match first.as_slice() {
        [] => return Ok(()),
        [a, b] => [a.clone(), b.clone()],
        [a] => match dialogs::pick(owner, false, None, Some("Choose the right file"))?.as_slice() {
            [] => return Ok(()),
            [b] => [a.clone(), b.clone()],
            _ => return Err("Choose one right file.".into()),
        },
        _ => return Err("Choose two files to compare.".into()),
    };
    open(owner, &paths, true)?;
    Ok(())
}

struct View {
    editors: [Editor; 2],
    titles: [String; 2],
    changes: Vec<usize>,
    current: Cell<usize>,
    syncing: Cell<bool>,
    ratio: Cell<i32>,
    dragging: Cell<bool>,
    font: Cell<HFONT>,
}
impl Drop for View {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.font.get());
        }
    }
}
fn pane(w: HWND, lines: &[&str], rows: &[Row], side: usize) -> Res<Editor> {
    let ed = unsafe { Editor::new(w)? };
    ed.syntax("Text", dark())?;
    let mut content = String::new();
    for (i, row) in rows.iter().enumerate() {
        if i != 0 {
            content.push('\n');
        }
        if let Some(n) = row.line[side] {
            content.push_str(lines[n]);
        }
    }
    ed.initial_text(&content)?;
    ed.send(SCI_SETMARGINTYPEN, 0, 5); // SC_MARGIN_RTEXT
    ed.send(SCI_SETMARGINWIDTHN, 0, px(w, 84) as isize);
    ed.send(SCI_SETSCROLLWIDTH, 1, 0);
    ed.send(SCI_SETSCROLLWIDTHTRACKING, 1, 0);
    let colors = if dark() {
        [0x393165, 0x405731, 0x39332e]
    } else {
        [0xd9dbff, 0xd9f6d9, 0xf3efec]
    };
    for (idx, color) in colors.into_iter().enumerate() {
        ed.send(SCI_MARKERDEFINE, idx, 22); // SC_MARK_BACKGROUND
        ed.send(SCI_MARKERSETBACK, idx, color);
    }
    for (i, row) in rows.iter().enumerate() {
        if let Some(n) = row.line[side] {
            let mark = if !row.changed {
                " "
            } else if side == 0 {
                "-"
            } else {
                "+"
            };
            let label = format!("{} {mark} \0", n + 1);
            ed.send(SCI_MARGINSETTEXT, i, label.as_ptr() as isize);
            ed.send(SCI_MARGINSETSTYLE, i, 33);
        }
        if row.changed {
            ed.send(
                SCI_MARKERADD,
                i,
                if row.line[side].is_some() {
                    side as isize
                } else {
                    2
                },
            );
        }
    }
    ed.send(SCI_SETREADONLY, 1, 0);
    Ok(ed)
}
const CLASS: &str = "BillsWorkbench.MyTextEditor.Compare";
fn read(p: &Path) -> Res<String> {
    if std::fs::metadata(p).map_err(|e| e.to_string())?.len() > 16 * 1024 * 1024 {
        return Err("Comparison supports files up to 16 MiB each.".into());
    }
    let s = files::read(p)?.0.replace("\r\n", "\n").replace('\r', "\n");
    if s.split('\n').take(100001).count() > 100000 {
        return Err("Comparison supports up to 100,000 lines per file.".into());
    }
    Ok(s)
}
pub(super) fn open(owner: HWND, paths: &[PathBuf; 2], show: bool) -> Res<HWND> {
    let input = [read(&paths[0])?, read(&paths[1])?];
    let lines = input.each_ref().map(|s| s.split('\n').collect::<Vec<_>>());
    let mut rows = vec![];
    align(&lines[0], &lines[1], (0, 0), 0, &mut rows);
    let changes = rows
        .iter()
        .enumerate()
        .filter(|(i, r)| r.changed && (*i == 0 || !rows[i - 1].changed))
        .map(|(i, _)| i)
        .collect();
    unsafe {
        let class = wide(CLASS);
        let mut wc: WNDCLASSW = zeroed();
        wc.hInstance = GetModuleHandleW(null());
        wc.lpszClassName = class.as_ptr();
        wc.lpfnWndProc = Some(proc);
        wc.hIcon = app_icon(wc.hInstance);
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        if RegisterClassW(&wc) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
            return Err("Could not register comparison window.".into());
        }
        let title = wide(format!(
            "Compare   {}   /   {}    -    MyTextEditor",
            files::name(&paths[0]),
            files::name(&paths[1])
        ));
        let w = CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            px(owner, 1040).min(GetSystemMetrics(SM_CXSCREEN)),
            px(owner, 700).min(GetSystemMetrics(SM_CYSCREEN)),
            owner,
            null_mut(),
            wc.hInstance,
            null(),
        );
        if w.is_null() {
            return Err("Could not create comparison window.".into());
        }
        let editors = match (pane(w, &lines[0], &rows, 0), pane(w, &lines[1], &rows, 1)) {
            (Ok(a), Ok(b)) => [a, b],
            (Err(e), _) | (_, Err(e)) => {
                DestroyWindow(w);
                return Err(e);
            }
        };
        let view = Box::new(View {
            editors,
            titles: paths.each_ref().map(|p| {
                format!(
                    "{}     {}",
                    files::name(p),
                    p.parent().unwrap_or(p).display()
                )
            }),
            changes,
            current: Cell::new(0),
            syncing: Cell::new(false),
            ratio: Cell::new(500),
            dragging: Cell::new(false),
            font: Cell::new(chrome::font(w, "Segoe UI", 14, 500)),
        });
        SetWindowLongPtrW(w, GWLP_USERDATA, Box::into_raw(view) as isize);
        SendMessageW(w, WM_SIZE, 0, 0);
        SendMessageW(w, JUMP, 0, 0);
        if show {
            ShowWindow(w, SW_SHOW);
            SetFocus(editors[0].hwnd);
        }
        Ok(w)
    }
}
const JUMP: u32 = WM_APP + 81;
pub fn key(m: &MSG) -> bool {
    unsafe {
        let w = GetAncestor(m.hwnd, GA_ROOT);
        if GetClassLongPtrW(w, GCLP_WNDPROC) != proc as *const () as usize {
            return false;
        }
        match m.wParam as u16 {
            VK_ESCAPE => {
                PostMessageW(w, WM_CLOSE, 0, 0);
            }
            VK_F7 => {
                SendMessageW(
                    w,
                    JUMP,
                    if GetKeyState(VK_SHIFT as i32) < 0 {
                        1
                    } else {
                        2
                    },
                    0,
                );
            }
            _ => return false,
        }
        true
    }
}
impl View {
    fn sync(&self, source: HWND) {
        if self.syncing.replace(true) {
            return;
        }
        if let Some(i) = self.editors.iter().position(|e| e.hwnd == source) {
            let (a, b) = (self.editors[i], self.editors[1 - i]);
            for (get, set) in [
                (SCI_GETZOOM, SCI_SETZOOM),
                (SCI_GETFIRSTVISIBLELINE, SCI_SETFIRSTVISIBLELINE),
            ] {
                let value = a.query(get);
                if b.query(get) != value {
                    b.send(set, value as usize, 0);
                }
            }
        }
        self.syncing.set(false);
    }
    fn jump(&self, w: HWND, dir: usize) {
        let len = self.changes.len();
        if len == 0 {
            return;
        }
        let index = match dir {
            1 => (self.current.get() + len - 1) % len,
            2 => (self.current.get() + 1) % len,
            _ => 0,
        };
        self.current.set(index);
        for ed in self.editors {
            let row = self.changes[index];
            let pos = ed.send(SCI_POSITIONFROMLINE, row, 0) as usize;
            ed.select(pos, pos);
            ed.send(SCI_SETFIRSTVISIBLELINE, row.saturating_sub(4), 0);
        }
        unsafe {
            InvalidateRect(w, null(), 0);
        }
    }
}
unsafe extern "system" fn proc(w: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    unsafe {
        let ptr = GetWindowLongPtrW(w, GWLP_USERDATA) as *mut View;
        if msg == WM_NCDESTROY {
            SetWindowLongPtrW(w, GWLP_USERDATA, 0);
            if !ptr.is_null() {
                drop(Box::from_raw(ptr));
            }
            return DefWindowProcW(w, msg, wp, lp);
        }
        if msg == WM_GETMINMAXINFO {
            (*(lp as *mut MINMAXINFO)).ptMinTrackSize = POINT {
                x: px(w, 550),
                y: px(w, 280),
            };
            return 0;
        }
        let Some(v) = ptr.as_ref() else {
            return DefWindowProcW(w, msg, wp, lp);
        };
        let mut rc: RECT = zeroed();
        GetClientRect(w, &mut rc);
        let (width, height) = (rc.right, rc.bottom);
        let p = |n| px(w, n);
        let split = (width * v.ratio.get() / 1000)
            .max(p(150))
            .min((width - p(150)).max(0));
        let (x, y) = (lp as i16 as i32, (lp >> 16) as i16 as i32);
        match msg {
            WM_DPICHANGED if lp != 0 => {
                let r = &*(lp as *const RECT);
                DeleteObject(v.font.replace(chrome::font(w, "Segoe UI", 14, 500)));
                for ed in v.editors {
                    ed.send(SCI_SETMARGINWIDTHN, 0, p(84) as isize);
                }
                SetWindowPos(
                    w,
                    null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            WM_SIZE => {
                chrome::place(
                    v.editors[0].hwnd,
                    rect(0, p(76), split - p(3), height - p(76)),
                    true,
                );
                chrome::place(
                    v.editors[1].hwnd,
                    rect(split + p(3), p(76), width - split - p(3), height - p(76)),
                    true,
                );
                InvalidateRect(w, null(), 0);
            }
            WM_NOTIFY if lp != 0 => {
                let hdr = &*(lp as *const NMHDR);
                if hdr.code == SCN_UPDATEUI {
                    v.sync(hdr.hwndFrom);
                }
            }
            WM_ERASEBKGND => return 1,
            WM_PAINT => {
                let mut ps: PAINTSTRUCT = zeroed();
                let dc = BeginPaint(w, &mut ps);
                let [base, page, ink, dim, accent, border] = chrome::palette();
                fill(dc, rc, base);
                fill(dc, rect(0, p(40), width, p(35)), page);
                fill(dc, rect(split - 1, p(40), 2, height), border);
                let title = if v.changes.is_empty() {
                    "No line differences".into()
                } else {
                    format!(
                        "Change {} of {}     Read-only",
                        v.current.get() + 1,
                        v.changes.len()
                    )
                };
                text(
                    dc,
                    rect(p(14), 0, width - p(262), p(40)),
                    &title,
                    ink,
                    v.font.get(),
                    false,
                );
                for (i, label) in ["Previous", "Next  F7"].iter().enumerate() {
                    let box_ = rect(width - p(224 - i as i32 * 110), p(5), p(104), p(30));
                    fill(dc, box_, page);
                    text(
                        dc,
                        box_,
                        label,
                        if v.changes.is_empty() { dim } else { accent },
                        v.font.get(),
                        true,
                    );
                }
                for (i, (start, end)) in [(0, split), (split, width)].into_iter().enumerate() {
                    text(
                        dc,
                        rect(start + p(12), p(40), end - start - p(22), p(35)),
                        &v.titles[i],
                        ink,
                        v.font.get(),
                        false,
                    );
                }
                EndPaint(w, &ps);
            }
            WM_LBUTTONDOWN if y < p(40) && x >= width - p(224) => {
                v.jump(w, if x < width - p(114) { 1 } else { 2 })
            }
            WM_LBUTTONDOWN if (x - split).abs() <= p(4) => {
                v.dragging.set(true);
                SetCapture(w);
            }
            WM_MOUSEMOVE if v.dragging.get() => {
                v.ratio.set((x * 1000 / width.max(1)).clamp(100, 900));
                SendMessageW(w, WM_SIZE, 0, 0);
            }
            WM_LBUTTONUP if v.dragging.get() => {
                v.dragging.set(false);
                ReleaseCapture();
            }
            WM_CAPTURECHANGED => v.dragging.set(false),
            WM_SETCURSOR if lp as u16 == HTCLIENT as u16 => {
                let mut pt: POINT = zeroed();
                GetCursorPos(&mut pt);
                ScreenToClient(w, &mut pt);
                let cursor = if pt.y < p(40) && pt.x >= width - p(224) {
                    IDC_HAND
                } else if (pt.x - split).abs() <= p(4) {
                    IDC_SIZEWE
                } else {
                    IDC_ARROW
                };
                SetCursor(LoadCursorW(null_mut(), cursor));
                return 1;
            }
            JUMP => v.jump(w, wp),
            _ => return DefWindowProcW(w, msg, wp, lp),
        }
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn alignment() {
        let mut rows = vec![];
        align(
            &["one", "two", "three", "four", "five", "six"],
            &["one", "new", "two", "three", "changed", "six"],
            (0, 0),
            0,
            &mut rows,
        );
        assert_eq!(rows.len(), 7);
        assert_eq!(rows[1].line, [None, Some(1)]);
        assert!(!rows[2].changed);
        assert_eq!(rows[4].line, [Some(3), Some(4)]);
        assert!(rows[4].changed);
        assert_eq!(rows[5].line, [Some(4), None]);
        let data: Vec<_> = (0..2000).map(|i| format!("line {i}")).collect();
        let a: Vec<_> = data.iter().map(String::as_str).collect();
        let mut b = a.clone();
        b.insert(123, "extra");
        b.remove(1801);
        rows.clear();
        align(&a, &b, (0, 0), 0, &mut rows);
        assert_eq!(rows.iter().filter(|r| r.changed).count(), 2);
        assert_eq!(rows[123].line, [None, Some(123)]);
        assert_eq!(rows[1801].line, [Some(1800), None]);
    }
    #[test]
    fn comparison_controls() {
        let dir = std::env::temp_dir().join(format!(
            "mte-compare-{}-{}",
            std::process::id(),
            files::now()
        ));
        std::fs::create_dir(&dir).unwrap();
        let paths = [dir.join("one.txt"), dir.join("two.txt")];
        let long = "same\n".repeat(110);
        let left = format!("top\nold\n{long}end\n");
        let right = format!("top\nnew\n{long}extra\nend\n").replace('\n', "\r\n");
        std::fs::write(&paths[0], &left).unwrap();
        std::fs::write(&paths[1], &right).unwrap();
        unsafe {
            for same in [false, true] {
                let inputs = if same {
                    [paths[0].clone(), paths[0].clone()]
                } else {
                    paths.clone()
                };
                let w = open(null_mut(), &inputs, false).unwrap();
                let v = &*(GetWindowLongPtrW(w, GWLP_USERDATA) as *const View);
                assert_eq!(v.changes.len(), if same { 0 } else { 2 });
                let [a, b] = v.editors;
                assert_eq!(a.query(SCI_GETREADONLY), 1);
                assert_eq!(b.query(SCI_GETREADONLY), 1);
                assert_eq!(a.query(SCI_GETLINECOUNT), b.query(SCI_GETLINECOUNT));
                if !same {
                    assert_ne!(a.send(SCI_MARKERGET, 1, 0) & 1, 0);
                    assert_ne!(b.send(SCI_MARKERGET, 1, 0) & 2, 0);
                    let mut m: MSG = zeroed();
                    m.message = WM_KEYDOWN;
                    m.wParam = VK_F7 as usize;
                    m.hwnd = b.hwnd;
                    assert!(key(&m));
                    assert_eq!(v.current.get(), 1);
                    assert_eq!(a.line(), 112);
                    a.send(SCI_SETFIRSTVISIBLELINE, 28, 0);
                    v.sync(a.hwnd);
                    assert_eq!(b.query(SCI_GETFIRSTVISIBLELINE), 28);
                    SendMessageW(w, JUMP, 1, 0);
                    assert_eq!(v.current.get(), 0);
                }
                DestroyWindow(w);
            }
        }
        assert_eq!(std::fs::read_to_string(&paths[0]).unwrap(), left);
        assert_eq!(std::fs::read_to_string(&paths[1]).unwrap(), right);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
