use super::*;
use windows_sys::Win32::{System::Com::CoTaskMemFree, UI::Shell::*};
pub fn file(w: HWND, save: bool, path: Option<&Path>) -> Res<Vec<PathBuf>> {
    pick(w, save, path, None)
}
pub fn pick(w: HWND, save: bool, path: Option<&Path>, title: Option<&str>) -> Res<Vec<PathBuf>> {
    unsafe {
        let title = title.map(wide);
        let mut buf = vec![0u16; 65536];
        if let Some(p) = path {
            let s = wide(p);
            if s.len() < buf.len() {
                buf[..s.len()].copy_from_slice(&s);
            }
        }
        let filters = wide(
            "All files\0*.*\0Text and Markdown\0*.txt;*.md;*.markdown\0Code and data\0*.py;*.ps1;*.rs;*.cs;*.js;*.ts;*.html;*.xml;*.json;*.sql\0",
        );
        let mut ofn: OPENFILENAMEW = zeroed();
        ofn.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = w;
        ofn.lpstrTitle = title.as_ref().map_or(null(), |s| s.as_ptr());
        ofn.lpstrFilter = filters.as_ptr();
        ofn.lpstrFile = buf.as_mut_ptr();
        ofn.nMaxFile = buf.len() as u32;
        ofn.Flags = OFN_EXPLORER
            | OFN_NOCHANGEDIR
            | OFN_PATHMUSTEXIST
            | OFN_HIDEREADONLY
            | if save {
                OFN_OVERWRITEPROMPT
            } else {
                OFN_FILEMUSTEXIST | OFN_ALLOWMULTISELECT
            };
        let ok = if save {
            GetSaveFileNameW(&mut ofn)
        } else {
            GetOpenFileNameW(&mut ofn)
        };
        if ok == 0 {
            if CommDlgExtendedError() != 0 {
                return Err("File picker failed. Try selecting fewer files.".into());
            }
            return Ok(vec![]);
        }
        let mut parts = buf
            .split(|&x| x == 0)
            .take_while(|s| !s.is_empty())
            .map(|s| PathBuf::from(OsString::from_wide(s)));
        let root = parts.next().ok_or("No file selected")?;
        if save {
            return Ok(vec![root]);
        }
        let names: Vec<_> = parts.map(|x| root.join(x)).collect();
        if names.is_empty() {
            Ok(vec![root])
        } else {
            Ok(names)
        }
    }
}
pub fn folder(w: HWND) -> Option<PathBuf> {
    unsafe {
        let title = wide("Choose a folder to browse and search");
        let mut bi: BROWSEINFOW = zeroed();
        bi.hwndOwner = w;
        bi.lpszTitle = title.as_ptr();
        bi.ulFlags = BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE | BIF_EDITBOX;
        let pid = SHBrowseForFolderW(&bi);
        if pid.is_null() {
            return None;
        }
        let mut buf = [0u16; 32768];
        let ok = SHGetPathFromIDListW(pid, buf.as_mut_ptr());
        CoTaskMemFree(pid.cast());
        if ok == 0 {
            return None;
        }
        Some(OsString::from_wide(&buf[..buf.iter().position(|&x| x == 0)?]).into())
    }
}

fn add(menu: HMENU, id: usize, label: &str, checked: bool) {
    unsafe {
        AppendMenuW(
            menu,
            if id == 0 {
                MF_SEPARATOR
            } else if checked {
                MF_CHECKED
            } else {
                MF_STRING
            },
            id,
            wide(label).as_ptr(),
        );
    }
}
fn group(parent: HMENU, name: &str, items: &[(usize, &str)]) -> HMENU {
    unsafe {
        let m = CreatePopupMenu();
        AppendMenuW(parent, MF_POPUP, m as usize, wide(name).as_ptr());
        for &(id, label) in items {
            add(m, id, label, false);
        }
        m
    }
}
pub fn menus(w: HWND) {
    unsafe {
        let menu = CreateMenu();
        let file = group(
            menu,
            "&File",
            &[
                (NEW, "&New tab\tCtrl+N"),
                (OPEN, "&Open files…\tCtrl+O"),
                (FOLDER, "Open &folder…\tCtrl+Shift+O"),
            ],
        );
        group(file, "Open &recent", &[]);
        for (id, s) in [
            (0, ""),
            (NOTE, "New Quick Note\tCtrl+Alt+N"),
            (REVERT, "Reload from disk\tCtrl+Shift+R"),
            (PIN, "Pin tab\tCtrl+Shift+P"),
            (SAVE, "&Save\tCtrl+S"),
            (SAVEAS, "Save &as…\tCtrl+Shift+S"),
            (SAVEALL, "Save a&ll\tCtrl+Alt+S"),
            (0, ""),
            (CLOSETAB, "&Close tab\tCtrl+W"),
            (QUIT, "E&xit\tAlt+F4"),
        ] {
            add(file, id, s, false);
        }
        group(
            menu,
            "&Edit",
            &[
                (UNDO, "Undo\tCtrl+Z"),
                (REDO, "Redo\tCtrl+Y"),
                (0, ""),
                (CUT, "Cut\tCtrl+X"),
                (COPY, "Copy\tCtrl+C"),
                (PASTE, "Paste\tCtrl+V"),
                (SELECTALL, "Select all\tCtrl+A"),
                (0, ""),
                (MATCHES, "Select all matches\tCtrl+Shift+L"),
                (ADDMATCH, "Add next match\tCtrl+D"),
                (DUPLICATE, "Duplicate line\tCtrl+Shift+D"),
                (COMPARE, "Compare files..."),
                (COMMENT, "Toggle line comment\tCtrl+/"),
            ],
        );
        group(
            menu,
            "&Search",
            &[
                (GOTO, "Go to line...\tCtrl+G"),
                (FIND, "Find…\tCtrl+F"),
                (SHOWREPLACE, "Replace…\tCtrl+H"),
                (NEXT, "Find next\tF3"),
                (PREV, "Find previous\tShift+F3"),
                (0, ""),
                (REGEX, "Use regular expressions"),
                (FINDDIR, "Find in folder…\tCtrl+Shift+F"),
                (REPLACEDIR, "Replace in folder…\tCtrl+Shift+H"),
            ],
        );
        group(
            menu,
            "&View",
            &[
                (SIDEBAR, "Folder browser\tCtrl+B"),
                (RESET_PANES, "Reset pane sizes"),
                (FOLLOW, "Browse active file’s folder"),
                (PREVIEW, "Live preview\tCtrl+Shift+V"),
                (0, ""),
                (FOLD, "Toggle fold\tCtrl+Shift+["),
                (FOLDALL, "Fold all"),
                (EXPANDALL, "Expand all\tCtrl+Shift+]"),
                (0, ""),
                (NEXTTAB, "Next tab\tCtrl+Tab"),
                (PREVTAB, "Previous tab\tCtrl+Shift+Tab"),
                (0, ""),
                (ZOOMIN, "Zoom in\tCtrl++"),
                (ZOOMOUT, "Zoom out\tCtrl+-"),
                (ZOOMRESET, "Reset zoom\tCtrl+0"),
            ],
        );
        let format = group(menu, "F&ormat", &[]);
        for (i, enc) in files::FORMATS.iter().enumerate() {
            add(format, ENC + i, enc, false);
        }
        add(format, 0, "", false);
        for (i, s) in ["Windows (CRLF)", "Unix (LF)", "Classic Mac (CR)"]
            .iter()
            .enumerate()
        {
            add(format, EOL + i, s, false);
        }
        group(
            menu,
            "&Settings",
            &[
                (THEME, "Dark mode\tCtrl+Shift+T"),
                (CURRENT, "Highlight current line"),
                (SPACES, "Show whitespace"),
                (0, ""),
                (AUTOINDENT, "Automatic indentation"),
                (INDENT, "Two-space indentation (off = four)"),
                (TABS, "Indent with tabs"),
                (0, ""),
                (GLOBAL_NOTE, "Global Quick Note shortcut (Ctrl+Alt+N)"),
                (EXPLORER, "Open with MyTextEditor in File Explorer"),
                (RESTORE, "Restore tabs on launch"),
                (UPDATES, "Automatic updates"),
                (CHECK, "Check for updates…"),
                (ABOUT, "About MyTextEditor"),
            ],
        );
        SetMenu(w, menu);
    }
}
pub fn sync(app: &App) {
    unsafe {
        let m = GetMenu(app.w);
        let recent = GetSubMenu(GetSubMenu(m, 0), 3);
        while GetMenuItemCount(recent) > 0 {
            DeleteMenu(recent, 0, MF_BYPOSITION);
        }
        let prefs = &app.store.prefs;
        for (i, path) in prefs.recent.iter().enumerate() {
            add(
                recent,
                RECENT + i,
                &path.display().to_string().replace('&', "&&"),
                false,
            );
        }
        if prefs.recent.is_empty() {
            AppendMenuW(recent, MF_GRAYED, 0, wide("No recent files").as_ptr());
        } else {
            add(recent, 0, "", false);
            add(recent, CLEARRECENT, "Clear recent files", false);
        }
        let check = |id: usize, val: bool| {
            CheckMenuItem(m, id as u32, if val { MF_CHECKED } else { MF_UNCHECKED });
        };
        for (id, val) in [
            (EXPLORER, explorer::enabled()),
            (REGEX, app.regex),
            (GLOBAL_NOTE, prefs.global_note),
            (PIN, app.active().pinned),
            (AUTOINDENT, prefs.autoindent),
            (THEME, prefs.dark),
            (CURRENT, prefs.current),
            (SPACES, prefs.spaces),
            (INDENT, prefs.indent == 2),
            (TABS, prefs.tabs),
            (RESTORE, prefs.restore),
            (UPDATES, prefs.updates),
            (SIDEBAR, app.side),
            (PREVIEW, app.active().preview),
        ] {
            check(id, val);
        }
        for (i, &enc) in files::FORMATS.iter().enumerate() {
            check(ENC + i, app.active().encoding == enc);
        }
        for i in 0..3 {
            check(EOL + i, app.ed().query(SCI_GETEOLMODE) == i as isize);
        }
    }
}
