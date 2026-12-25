//! Folder commands operate on one visible entry, never a user-entered path.
use super::*;
use std::{fs, os::windows::fs::MetadataExt};
use windows_sys::Win32::{
    Storage::FileSystem::MoveFileW,
    UI::Shell::{FO_DELETE, FOF_ALLOWUNDO, FOF_WANTNUKEWARNING, SHFILEOPSTRUCTW, SHFileOperationW},
};

pub struct NameAction {
    pub id: usize,
    target: PathBuf,
}

fn child(parent: &Path, name: &str) -> Res<PathBuf> {
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    let device = matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|prefix| {
        stem.strip_prefix(prefix)
            .is_some_and(|s| s.len() == 1 && s.as_bytes()[0].is_ascii_digit())
    });
    if name.trim().is_empty()
        || name.ends_with([' ', '.'])
        || name
            .chars()
            .any(|c| c.is_control() || "\\/:*?\"<>|".contains(c))
        || device
    {
        return Err("Enter a single valid Windows name without a path or trailing period.".into());
    }
    Ok(parent.join(name))
}

// Compare components so C:\A doesn't also match C:\ABC and case differences
// in paths opened from Explorer don't orphan a tab.
fn suffix<'a>(path: &'a Path, root: &Path) -> Option<&'a Path> {
    let mut parts = path.components();
    for part in root.components() {
        if parts.next()?.as_os_str().to_string_lossy().to_lowercase()
            != part.as_os_str().to_string_lossy().to_lowercase()
        {
            return None;
        }
    }
    Some(parts.as_path())
}
fn remap(p: &Path, from: &Path, to: &Path) -> Option<PathBuf> {
    let tail = suffix(p, from)?;
    Some(if tail.as_os_str().is_empty() {
        to.to_owned()
    } else {
        to.join(tail)
    })
}

fn shell_delete(w: HWND, path: &Path) -> Res<bool> {
    let mut from = wide(path);
    from.push(0);
    let mut op: SHFILEOPSTRUCTW = unsafe { zeroed() };
    op.hwnd = w;
    op.wFunc = FO_DELETE;
    op.pFrom = from.as_ptr();
    op.fFlags = (FOF_ALLOWUNDO | FOF_WANTNUKEWARNING) as u16;
    let rc = unsafe { SHFileOperationW(&mut op) };
    if op.fAnyOperationsAborted != 0 {
        return Ok(false);
    }
    if rc != 0 {
        return Err(format!("Windows could not delete this item (error {rc})."));
    }
    Ok(true)
}

impl App {
    fn selected_entry(&self) -> Option<PathBuf> {
        self.entries
            .get(unsafe { SendMessageW(self.ui.list, LB_GETCURSEL, 0, 0) } as usize)
            .cloned()
    }
    pub fn tree_menu(&mut self, lp: isize) -> Res<()> {
        unsafe {
            let list = self.ui.list;
            let mut pt = POINT {
                x: lp as i16 as i32,
                y: (lp >> 16) as i16 as i32,
            };
            let mut r: RECT = zeroed();
            if lp == -1 {
                let row = SendMessageW(list, LB_GETCURSEL, 0, 0);
                if row >= 0 {
                    SendMessageW(
                        list,
                        LB_GETITEMRECT,
                        row as usize,
                        (&mut r as *mut RECT) as isize,
                    );
                }
                pt = POINT { x: 12, y: r.bottom };
            } else {
                ScreenToClient(list, &mut pt);
                let hit = SendMessageW(
                    list,
                    LB_ITEMFROMPOINT,
                    0,
                    ((pt.y as isize) << 16) | (pt.x as u16 as isize),
                );
                let i = (hit & 0xffff) as usize;
                let valid = hit >> 16 == 0
                    && i < self.entries.len()
                    && SendMessageW(list, LB_GETITEMRECT, i, (&mut r as *mut RECT) as isize)
                        != LB_ERR as isize
                    && PtInRect(&r, pt) != 0;
                SendMessageW(list, LB_SETCURSEL, if valid { i } else { usize::MAX }, 0);
            }
            SetFocus(list);
            ClientToScreen(list, &mut pt);
            let menu = CreatePopupMenu();
            let selected = self.selected_entry().is_some();
            for (id, label) in [
                (NEW_FILE, "New file..."),
                (NEW_FOLDER, "New folder..."),
                (0, ""),
                (RENAME, "Rename...\tF2"),
                (TRASH, "Delete...\tDel"),
                (0, ""),
                (RELOAD, "Refresh"),
            ] {
                let flags = if id == 0 {
                    MF_SEPARATOR
                } else if !selected && matches!(id, RENAME | TRASH) {
                    MF_GRAYED
                } else {
                    MF_STRING
                };
                AppendMenuW(menu, flags, id, wide(label).as_ptr());
            }
            let id = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                0,
                self.w,
                null_mut(),
            ) as usize;
            DestroyMenu(menu);
            if id != 0 {
                self.command(id)?;
            }
        }
        Ok(())
    }
    pub fn start_tree_action(&mut self, id: usize) -> Res<()> {
        let root = self.folder.clone().ok_or("Open a folder first.")?;
        let selected = self.selected_entry();
        let target = if matches!(id, NEW_FILE | NEW_FOLDER) {
            match selected {
                Some(p) if self.tree.dirs.contains(&p) => p,
                Some(p) => p.parent().unwrap_or(&root).to_owned(),
                None => root,
            }
        } else {
            selected.ok_or("Choose a file or folder first.")?
        };
        self.naming = None;
        if id == TRASH {
            self.guard_item(&target, true)?;
            let message = format!(
                "Delete {}?\n\n{}\n\nWindows will use the Recycle Bin when available. Deletion on a network share can be permanent.",
                if target.is_dir() {
                    "this folder and its contents"
                } else {
                    "this file"
                },
                target.display()
            );
            if dialog(self.w, &message, MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) == IDYES {
                self.delete_entry(&target, shell_delete)?;
            }
            self.layout();
            return Ok(());
        }
        let value = if id == RENAME {
            files::name(&target)
        } else {
            String::new()
        };
        self.notice = target.display().to_string();
        self.naming = Some(NameAction { id, target });
        self.mode = 0;
        self.stop_search();
        self.layout();
        unsafe {
            SetWindowTextW(self.ui.name, wide(value).as_ptr());
            SetFocus(self.ui.name);
            SendMessageW(self.ui.name, EM_SETSEL, 0, -1);
        }
        Ok(())
    }
    fn guard_item(&self, target: &Path, delete: bool) -> Res<()> {
        if !self.entries.iter().any(|p| p == target) || !target.is_absolute() {
            return Err("The folder changed. Refresh and choose the item again.".into());
        }
        let meta = fs::symlink_metadata(target).map_err(|e| e.to_string())?;
        if meta.file_attributes() & 0x400 != 0 {
            return Err("Manage links and junctions in File Explorer.".into());
        }
        if suffix(&self.store.dir, target).is_some()
            || target.parent() == Some(&self.store.dir)
                && files::name(target).starts_with("session.")
        {
            return Err("This item is in use by the recovery session.".into());
        }
        for tab in &self.tabs {
            if let Some(path) = &tab.path {
                if suffix(path, target).is_some() {
                    tab.ready_to_save()?;
                    if delete && (tab.dirty() || tab.disk.offline) {
                        return Err(format!("Save or close {} before deleting.", tab.title()));
                    }
                } else if files::same(path, target) {
                    return Err("Close the linked file first.".into());
                }
            }
        }
        Ok(())
    }
    pub fn delete_entry(
        &mut self,
        target: &Path,
        delete: impl FnOnce(HWND, &Path) -> Res<bool>,
    ) -> Res<()> {
        self.guard_item(target, true)?;
        if !delete(self.w, target)? {
            return Ok(());
        }
        self.stop_search();
        let active = self.ed().hwnd;
        self.tabs.retain(|tab| {
            let remove = tab
                .path
                .as_ref()
                .is_some_and(|p| suffix(p, target).is_some());
            if remove {
                unsafe {
                    DestroyWindow(tab.ed.hwnd);
                }
            }
            !remove
        });
        self.store
            .prefs
            .recent
            .retain(|p| suffix(p, target).is_none());
        self.tree.expanded.retain(|p| suffix(p, target).is_none());
        if self.tabs.is_empty() {
            self.blank()?;
        } else {
            self.switch(
                self.tabs
                    .iter()
                    .position(|t| t.ed.hwnd == active)
                    .unwrap_or_else(|| self.index.min(self.tabs.len() - 1)),
            );
        }
        self.persist()?;
        self.command(RELOAD)
    }
    pub fn finish_name(&mut self) -> Res<()> {
        let Some(op) = &self.naming else {
            return Ok(());
        };
        let id = op.id;
        let from = op.target.clone();
        let parent = if id == RENAME {
            from.parent().ok_or("Cannot rename the root.")?
        } else {
            from.as_path()
        };
        let to = child(parent, &chrome::get(self.ui.name))?;
        let root = self.folder.clone().ok_or("Folder closed.")?;
        if !parent.starts_with(&root) || (parent != root && !self.tree.dirs.contains(parent)) {
            return Err("The destination changed. Refresh the folder and try again.".into());
        }
        if id == RENAME {
            self.guard_item(&from, false)?;
            if from != to {
                // MoveFileW never overwrites an existing destination.
                if unsafe { MoveFileW(wide(&from).as_ptr(), wide(&to).as_ptr()) } == 0 {
                    return Err(std::io::Error::last_os_error().to_string());
                }
                for p in &mut self.store.prefs.recent {
                    if let Some(new) = remap(p, &from, &to) {
                        *p = new;
                    }
                }
                self.tree.expanded = self
                    .tree
                    .expanded
                    .drain()
                    .map(|p| remap(&p, &from, &to).unwrap_or(p))
                    .collect();
                for t in &mut self.tabs {
                    if let Some(path) = t.path.as_ref().and_then(|p| remap(p, &from, &to)) {
                        t.lang = language::language(&path);
                        t.identity = Some(files::identity(&path));
                        t.path = Some(path);
                        t.disk = Default::default();
                        t.apply(&self.store.prefs)?;
                    }
                }
            }
        } else if id == NEW_FOLDER {
            fs::create_dir(&to).map_err(|e| e.to_string())?;
        } else {
            fs::File::create_new(&to).map_err(|e| e.to_string())?;
        }
        self.naming = None;
        if parent != root {
            self.tree.expanded.insert(parent.to_owned());
        }
        self.layout();
        self.persist()?;
        self.browse(root)?;
        if let Some(i) = self.entries.iter().position(|p| p == &to) {
            unsafe {
                SendMessageW(self.ui.list, LB_SETCURSEL, i, 0);
            }
        }
        if id == NEW_FILE {
            self.open(&to, true)?;
        } else {
            unsafe {
                SetFocus(self.ui.list);
            }
        }
        Ok(())
    }
}
