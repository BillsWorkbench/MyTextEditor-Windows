use super::*;
use std::collections::HashSet;

#[derive(Default)]
pub struct Tree {
    pub expanded: HashSet<PathBuf>,
    pub dirs: HashSet<PathBuf>,
    pub loading: Option<Receiver<Res<Listing>>>,
}
pub struct Listing {
    paths: Vec<PathBuf>,
    labels: Vec<String>,
    dirs: HashSet<PathBuf>,
    skipped: usize,
}
fn listing(root: &Path, expanded: &HashSet<PathBuf>) -> Res<Listing> {
    use std::os::windows::fs::MetadataExt;
    fn visit(dir: &Path, depth: usize, expanded: &HashSet<PathBuf>, out: &mut Listing) -> Res<()> {
        let mut entries = std::fs::read_dir(dir)
            .map_err(|e| format!("{}\n{e}", dir.display()))?
            .filter_map(|e| e.ok())
            .filter_map(|e| {
                let meta = e.metadata().ok()?;
                Some((
                    !meta.is_dir(),
                    e.file_name().to_string_lossy().to_lowercase(),
                    e.path(),
                    meta.file_attributes() & 0x400 != 0,
                ))
            })
            .collect::<Vec<_>>();
        entries.sort();
        for (file, _, path, link) in entries {
            let open = !file && expanded.contains(&path) && !link && depth < 48;
            let marker = if file {
                " "
            } else if open {
                "\u{25be}"
            } else {
                "\u{25b8}"
            };
            out.labels.push(format!(
                "  {}{marker}  {}",
                "    ".repeat(depth),
                files::name(&path)
            ));
            out.paths.push(path.clone());
            if !file && !link {
                out.dirs.insert(path.clone());
            }
            if open && visit(&path, depth + 1, expanded, out).is_err() {
                out.skipped += 1;
            }
        }
        Ok(())
    }
    let mut out = Listing {
        paths: vec![],
        labels: vec![],
        dirs: HashSet::new(),
        skipped: 0,
    };
    visit(root, 0, expanded, &mut out)?;
    Ok(out)
}
impl App {
    fn show_listing(&mut self, out: Listing) {
        unsafe {
            let list = self.ui.list;
            let top = SendMessageW(list, LB_GETTOPINDEX, 0, 0);
            let prev = self
                .entries
                .get(SendMessageW(list, LB_GETCURSEL, 0, 0) as usize)
                .cloned();
            self.tree.dirs = out.dirs;
            self.entries = out.paths;
            self.ui.folder_items(out.labels, &self.entries, &self.tabs);
            if let Some(i) = prev.and_then(|p| self.entries.iter().position(|x| *x == p)) {
                SendMessageW(list, LB_SETCURSEL, i, 0);
            }
            SendMessageW(list, LB_SETTOPINDEX, top.max(0) as usize, 0);
        }
        if out.skipped > 0 {
            self.notice = format!("{} folders unavailable", out.skipped);
        }
        self.layout();
    }
    pub fn browse(&mut self, path: PathBuf) -> Res<()> {
        let root = std::path::absolute(path).map_err(|e| e.to_string())?;
        let changed = self.folder.as_ref() != Some(&root);
        let background = files::remote(&root);
        let state = if changed {
            HashSet::new()
        } else {
            self.tree.expanded.clone()
        };
        // Small local folders usually finish within one frame. Slow or
        // remote listings hand off to the existing nonblocking polling path.
        let (tx, rx) = std::sync::mpsc::channel();
        let scan = root.clone();

        std::thread::spawn(move || {
            let _ = tx.send(listing(&scan, &state));
        });
        let ready = if background {
            None
        } else {
            match rx.recv_timeout(std::time::Duration::from_millis(16)) {
                Ok(out) => Some(out?),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
                Err(_) => return Err("Folder scan interrupted.".into()),
            }
        };
        self.tree.loading = None;
        if changed {
            self.stop_search();
            self.tree = Tree::default();
            self.entries.clear();
            chrome::list_items(self.ui.list, std::iter::empty());
        }
        self.folder = Some(root.clone());
        self.side = true;
        if let Some(out) = ready {
            self.show_listing(out);
        } else {
            self.tree.loading = Some(rx);
            self.notice = "Reading folder...".into();
            self.layout();
        }
        Ok(())
    }
    pub fn poll_tree(&mut self) {
        if let Some(rx) = &self.tree.loading {
            match rx.try_recv() {
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Ok(Ok(out)) => {
                    self.notice.clear();
                    self.show_listing(out);
                }
                _ => {
                    self.notice = "Folder unavailable. Click refresh to retry.".into();
                    unsafe {
                        InvalidateRect(self.w, null(), 0);
                    }
                }
            }
            self.tree.loading = None;
        }
    }
    // A native list box also changes selection on keyboard navigation and
    // when clicking the blank space below the last item. Only open actual rows.
    pub fn click_file(&mut self, lp: LPARAM) -> Res<()> {
        unsafe {
            let list = self.ui.list;
            let i = SendMessageW(list, LB_GETCURSEL, 0, 0) as usize;
            let Some(path) = self.entries.get(i) else {
                return Ok(());
            };
            if self.tree.dirs.contains(path) {
                return Ok(());
            }
            let pt = POINT {
                x: lp as i16 as i32,
                y: (lp >> 16) as i16 as i32,
            };
            let mut bounds: RECT = zeroed();
            let mut row: RECT = zeroed();
            if GetClientRect(list, &mut bounds) != 0
                && PtInRect(&bounds, pt) != 0
                && SendMessageW(list, LB_GETITEMRECT, i, (&mut row as *mut RECT) as isize)
                    != LB_ERR as isize
                && PtInRect(&row, pt) != 0
            {
                self.command(LIST)?;
            }
        }
        Ok(())
    }
    pub fn open_row(&mut self, i: usize) -> Res<()> {
        if let Some(path) = self.entries.get(i).cloned() {
            if self.tree.dirs.contains(&path) {
                if !self.tree.expanded.remove(&path) {
                    self.tree.expanded.insert(path);
                }
                if let Some(root) = self.folder.clone() {
                    self.browse(root)?;
                }
            } else {
                self.open(&path, true)?;
            }
        }
        Ok(())
    }
    fn pinned_count(&self) -> usize {
        self.tabs.iter().take_while(|t| t.pinned).count()
    }
    pub fn toggle_pin(&mut self) {
        let mut tab = self.tabs.remove(self.index);
        tab.pinned = !tab.pinned;
        let i = self.pinned_count();
        self.tabs.insert(i, tab);
        self.switch(i);
    }
    pub fn move_tab(&mut self, from: usize, to: usize) {
        if from >= self.tabs.len() || to >= self.tabs.len() {
            return;
        }
        let n = self.pinned_count();
        let to = if self.tabs[from].pinned {
            to.min(n - 1)
        } else {
            to.max(n)
        };
        if from != to {
            let tab = self.tabs.remove(from);
            self.tabs.insert(to, tab);
            self.switch(to);
            self.snapshot_later();
        }
    }
    pub fn tab_at(&self, p: POINT) -> Option<usize> {
        let id = self.ui.hit(p)?;
        if (TAB..TAB_CLOSE).contains(&id) {
            Some(id - TAB)
        } else if id >= TAB_CLOSE {
            Some(id - TAB_CLOSE)
        } else {
            None
        }
    }
    pub fn tab_menu(&mut self, i: usize, mut p: POINT) -> Res<()> {
        if i >= self.tabs.len() {
            return Ok(());
        }
        self.switch(i);
        unsafe {
            let menu = CreatePopupMenu();
            let label = if self.active().pinned {
                "Unpin tab"
            } else {
                "Pin tab"
            };
            for (id, text) in [(PIN, label), (CLOSETAB, "Close tab")] {
                AppendMenuW(menu, MF_STRING, id, wide(text).as_ptr());
            }
            ClientToScreen(self.w, &mut p);
            let cmd = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                p.x,
                p.y,
                0,
                self.w,
                null_mut(),
            ) as usize;
            DestroyMenu(menu);
            if cmd != 0 {
                self.command(cmd)?;
            }
        }
        Ok(())
    }
}
pub fn geometry(w: HWND) -> serde_json::Value {
    unsafe {
        let mut wp: WINDOWPLACEMENT = zeroed();
        wp.length = size_of::<WINDOWPLACEMENT>() as u32;
        if GetWindowPlacement(w, &mut wp) == 0 {
            return serde_json::Value::Null;
        }
        let r = wp.rcNormalPosition;
        let mut mi: MONITORINFO = zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST), &mut mi);
        // WINDOWPLACEMENT uses workspace coordinates, CreateWindow uses screen coordinates.
        serde_json::json!({"x":r.left+mi.rcWork.left-mi.rcMonitor.left,"y":r.top+mi.rcWork.top-mi.rcMonitor.top,
            "dpi":GetDpiForWindow(w),"width":r.right-r.left,"height":r.bottom-r.top,"max":wp.showCmd==SW_SHOWMAXIMIZED as u32 || (IsIconic(w)!=0 && wp.flags & WPF_RESTORETOMAXIMIZED!=0)})
    }
}

fn fit(v: &serde_json::Value, area: RECT, dpi: i64) -> (i32, i32, i32, i32) {
    let old = v["dpi"].as_i64().unwrap_or(dpi).clamp(48, 960);
    let dimension = |key: &str, default: i64, min: i64, limit: i32| {
        let value = v[key]
            .as_i64()
            .map(|v| v.clamp(1, 100_000) * dpi / old)
            .unwrap_or(default * dpi / 96);
        value.max(min * dpi / 96).min(limit.max(1) as i64) as i32
    };
    let width = dimension("width", 1100, 566, area.right - area.left);
    let height = dimension("height", 730, 345, area.bottom - area.top);
    let coord = |key: &str, start: i32, end: i32| {
        v[key]
            .as_i64()
            .map(|n| n.clamp(start as i64, end.max(start) as i64) as i32)
            .unwrap_or(CW_USEDEFAULT)
    };
    (
        coord("x", area.left, area.right - width),
        coord("y", area.top, area.bottom - height),
        width,
        height,
    )
}
pub fn window_size(v: &serde_json::Value) -> (i32, i32, i32, i32, i32) {
    unsafe {
        let point = |key: &str| v[key].as_i64().unwrap_or(0).clamp(-100000, 100000) as i32;
        let monitor = MonitorFromPoint(
            POINT {
                x: point("x"),
                y: point("y"),
            },
            MONITOR_DEFAULTTONEAREST,
        );
        let mut mi: MONITORINFO = zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &mut mi) == 0 {
            SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut mi.rcWork as *mut RECT).cast(), 0);
        }
        let (mut dx, mut dy) = (96, 96);
        if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) != 0 {
            dx = GetDpiForSystem();
        }
        let (x, y, w, h) = fit(v, mi.rcWork, dx.clamp(48, 960) as i64);
        (
            x,
            y,
            w,
            h,
            if v["max"].as_bool() == Some(true) {
                SW_SHOWMAXIMIZED
            } else {
                SW_SHOWNORMAL
            },
        )
    }
}
#[test]
fn monitor_scaling_and_missing_screen() {
    let saved = serde_json::json!({"x":-1830,"y":120,"width":800,"height":500,"dpi":96});
    let left = RECT {
        left: -1920,
        top: 0,
        right: 0,
        bottom: 1040,
    };
    assert_eq!(fit(&saved, left, 144), (-1830, 120, 1200, 750));
    let small = RECT {
        left: 0,
        top: 48,
        right: 1280,
        bottom: 720,
    };
    assert_eq!(fit(&saved, small, 192), (0, 48, 1280, 672));
    let invalid =
        serde_json::json!({"x":i64::MAX,"y":i64::MIN,"dpi":0,"width":-1,"height":i64::MAX});
    assert_eq!(fit(&invalid, small, 96), (714, 48, 566, 672));
}
