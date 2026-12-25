use super::*;
#[test]
fn native_workspace_roundtrip() {
    unsafe {
        let dir =
            std::env::temp_dir().join(format!("mte-ui-{}-{}", std::process::id(), files::now()));
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("example.md");
        std::fs::write(&file, b"\xef\xbb\xbf# Alpha\r\nAlpha example\r\n").unwrap();
        let new = || test_app(&dir);
        let other = dir.join("other");
        std::fs::create_dir(&other).unwrap();
        std::fs::write(other.join("example.md"), "Other file").unwrap();
        let row_font = |app: &App| {
            let row = app
                .entries
                .iter()
                .position(|p| p.ends_with("example.md"))
                .unwrap();
            let font = SendMessageW(app.ui.list, LB_GETITEMDATA, row, 0);
            assert_ne!(font, LB_ERR as isize);
            if font == 0 {
                return 400;
            }
            let mut info: LOGFONTW = zeroed();
            assert_ne!(
                GetObjectW(
                    font as HFONT,
                    size_of::<LOGFONTW>() as i32,
                    (&mut info as *mut LOGFONTW).cast()
                ),
                0
            );
            info.lfWeight
        };
        let mut a = new();
        a.blank().unwrap();
        a.open(&file, true).unwrap();
        assert_eq!(a.tabs.len(), 1);
        a.browse(dir.clone()).unwrap();
        assert_eq!(row_font(&a), 400);
        // Ordinary typing is coalesced into EDITED, independent of menu commands.
        a.ed().replace(0, 0, "Edit");
        a.handle(EDITED, 0, 0).unwrap();
        assert_eq!(row_font(&a), 700);
        a.command(UNDO).unwrap();
        assert_eq!(row_font(&a), 400);
        a.ed().select(2, 7);
        a.command(ADDMATCH).unwrap();
        assert_eq!(a.ed().query(SCI_GETSELECTIONS), 2);
        a.ed().select(0, 0);
        a.command(PREVIEW).unwrap();
        assert!(a.preview.unwrap().text().unwrap().starts_with("Alpha"));
        a.command(THEME).unwrap();
        assert!(a.store.prefs.dark);
        a.command(SHOWREPLACE).unwrap();
        SetWindowTextW(a.ui.find, wide("Alpha").as_ptr());
        SetWindowTextW(a.ui.repl, wide("Beta").as_ptr());
        a.command(ALL).unwrap();
        assert_eq!(a.ed().text().unwrap(), "# Beta\r\nBeta example\r\n");
        assert!(a.active().dirty());
        a.command(NEW).unwrap();
        assert_eq!(row_font(&a), 700);
        a.browse(other).unwrap();
        assert_eq!(row_font(&a), 400);
        a.browse(dir.clone()).unwrap();
        assert_eq!(row_font(&a), 700);
        a.command(EOL + 2).unwrap();
        a.ed().replace(0, 0, "private draft");
        a.command(PREVTAB).unwrap();
        a.command(UNDO).unwrap();
        assert!(!a.active().dirty());
        assert_eq!(row_font(&a), 400);
        a.command(REDO).unwrap();
        assert_eq!(row_font(&a), 700);
        a.command(SAVE).unwrap();
        assert_eq!(row_font(&a), 400);
        assert_eq!(
            std::fs::read(&file).unwrap(),
            b"\xef\xbb\xbf# Beta\r\nBeta example\r\n"
        );
        a.browse(dir.clone()).unwrap();
        a.persist().unwrap();
        DestroyWindow(a.w);
        drop(a);
        let mut b = new();
        b.restore();
        assert_eq!(b.tabs.len(), 2);
        assert_eq!(b.index, 0);
        assert!(b.active().preview && b.store.prefs.dark);
        assert_eq!(b.tabs[1].ed.text().unwrap(), "private draft");
        assert!(b.tabs[1].dirty());
        assert_eq!(b.tabs[1].ed.query(SCI_GETEOLMODE), 2);
        assert!(!b.tabs[0].dirty());
        assert_eq!(b.store.prefs.recent[0], file);
        for ext in [
            "rs", "cpp", "cs", "js", "ts", "php", "java", "ps1", "json", "xml", "html", "yaml",
            "py", "sql", "ini", "css", "sh", "md",
        ] {
            let lang = language::language(&PathBuf::from(format!("file.{ext}")));
            assert_ne!(lang, "Text");
            b.ed().syntax(lang, false).unwrap();
        }
        b.store.prefs.restore = false;
        b.command(NEW).unwrap();
        b.ed().replace(0, 0, "second draft");
        b.switch(1);
        b.persist().unwrap();
        DestroyWindow(b.w);
        drop(b);
        let mut c = new();
        c.restore();
        assert_eq!(c.tabs.len(), 2);
        assert_eq!(c.ed().text().unwrap(), "private draft");
        assert_eq!(c.tabs[1].ed.text().unwrap(), "second draft");
        DestroyWindow(c.w);
        drop(c);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

fn test_app(dir: &Path) -> App {
    unsafe {
        let w = CreateWindowExW(
            0,
            wide("STATIC").as_ptr(),
            null(),
            WS_POPUP | WS_CLIPCHILDREN,
            0,
            0,
            980,
            610,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        assert!(!w.is_null());
        let store = Store::new(dir.to_owned(), false).unwrap();
        App::new(w, store, false, Instant::now()).unwrap()
    }
}

#[test]
fn code_editing_and_folded_navigation() {
    unsafe {
        let dir = std::env::temp_dir().join(format!("mte-code-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let mut a = test_app(&dir);
        let text = "def sample():\n    x = (3 + 1)\n    return x\nnext_value = 5\n";
        a.add(
            Some(dir.join("one.py")),
            text,
            files::UTF8,
            String::new(),
            false,
        )
        .unwrap();
        let ed = a.ed();
        ed.send(SCI_COLOURISE, 0, -1);
        ed.select(11, 11);
        assert_eq!(ed.braces(), Some((10, 11)));
        ed.show_braces();
        ed.select(13, 13);
        ed.newline("Python", 4);
        assert!(ed.text().unwrap().starts_with("def sample():\n    \n    x"));
        a.command(UNDO).unwrap();
        assert_eq!(ed.text().unwrap(), text);
        ed.go_line(2).unwrap();
        a.command(DUPLICATE).unwrap();
        assert_eq!(ed.text().unwrap().matches("x = (3 + 1)").count(), 2);
        a.command(UNDO).unwrap();
        ed.go_line(1).unwrap();
        ed.send(SCI_COLOURISE, 0, -1);
        assert_ne!(ed.send(SCI_GETFOLDLEVEL, 0, 0) & 0x2000, 0);
        a.command(FOLD).unwrap();
        assert_eq!(ed.send(SCI_GETLINEVISIBLE, 1, 0), 0);
        a.command(GOTO).unwrap();
        SetWindowTextW(a.ui.line, wide("3").as_ptr());
        a.command(GO).unwrap();
        assert_eq!(ed.line(), 2);
        assert_eq!(ed.send(SCI_GETLINEVISIBLE, 2, 0), 1);
        assert!(ed.go_line(999).is_err());
        assert_eq!(ed.line(), 2);
        a.command(FOLDALL).unwrap();
        assert_eq!(ed.send(SCI_GETLINEVISIBLE, 1, 0), 0);
        a.command(EXPANDALL).unwrap();
        assert_eq!(ed.send(SCI_GETLINEVISIBLE, 1, 0), 1);
        ed.initial_text("if ok:\r\n    print(2)").unwrap();
        let end = ed.query(SCI_GETLENGTH) as usize;
        ed.select(end, end);
        ed.newline("Python", 4);
        assert!(ed.text().unwrap().ends_with("\r\n    "));
        DestroyWindow(a.w);
        drop(a);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
#[test]
fn pins_tree_and_backup_recovery() {
    use std::fs;
    let dir = std::env::temp_dir().join(format!("mte-pins-{}", std::process::id()));
    let sub = dir.join("folder");
    let nested = sub.join("inside");
    fs::create_dir_all(&nested).unwrap();
    let file = nested.join("a.py");
    fs::write(&file, "alpha\nbeta\ngamma").unwrap();
    let mut a = test_app(&dir);
    a.open(&file, true).unwrap();
    a.ed().go_line(2).unwrap();
    a.command(NEW).unwrap();
    a.ed().replace(0, 0, "pin me");
    a.command(PIN).unwrap();
    assert_eq!(a.index, 0);
    a.command(NEW).unwrap();
    a.ed().replace(0, 0, "drag me");
    a.move_tab(2, 0);
    assert_eq!(a.index, 1);
    assert_eq!(a.tabs[0].ed.text().unwrap(), "pin me");
    assert_eq!(a.tabs[1].ed.text().unwrap(), "drag me");
    a.browse(dir.clone()).unwrap();
    for path in [&sub, &nested] {
        a.open_row(a.entries.iter().position(|p| p == path).unwrap())
            .unwrap();
    }
    assert!(a.entries.contains(&file));
    a.persist().unwrap();
    a.ed().replace(0, 0, "more ");
    a.persist().unwrap();
    unsafe {
        DestroyWindow(a.w);
    }
    drop(a);
    fs::write(dir.join("session.json"), b"incomplete").unwrap();
    let mut b = test_app(&dir);
    assert_eq!(b.store.initial["window"]["width"], 980);
    b.restore();
    assert_eq!(b.tabs.len(), 3);
    assert_eq!(b.index, 1);
    assert!(b.tabs[0].pinned);
    assert_eq!(b.ed().text().unwrap(), "drag me");
    assert_eq!(b.tabs[2].ed.line(), 1);
    assert!(b.entries.contains(&file));
    b.switch(2);
    fs::write(&file, "new\non disk").unwrap();
    b.command(REVERT).unwrap();
    for _ in 0..200 {
        std::thread::sleep(std::time::Duration::from_millis(10));
        b.poll_disk().unwrap();
        if b.ed().text().unwrap() == "new\non disk" {
            break;
        }
    }
    assert_eq!(b.ed().text().unwrap(), "new\non disk");
    assert!(!b.active().dirty());
    assert_eq!(b.ed().line(), 1);
    unsafe {
        DestroyWindow(b.w);
    }
    drop(b);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn writing_while_typing_keeps_new_edits() {
    use std::fs;
    let dir = std::env::temp_dir().join(format!("mte-write-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("working.txt");
    fs::write(&path, "original").unwrap();
    let mut app = test_app(&dir);
    app.open(&path, true).unwrap();
    app.ed().replace(0, 8, "first save");
    app.queue_save().unwrap();
    assert!(app.writing());
    assert!(app.close_tab().is_err());
    app.ed().replace(0, 0, "more before ");
    let wait = |app: &mut App| {
        for _ in 0..250 {
            std::thread::sleep(std::time::Duration::from_millis(8));
            app.poll_disk().unwrap();
            if !app.writing() {
                break;
            }
        }
        assert!(!app.writing());
    };
    wait(&mut app);
    assert_eq!(fs::read_to_string(&path).unwrap(), "first save");
    assert!(app.active().dirty());
    assert_eq!(app.ed().text().unwrap(), "more before first save");
    app.queue_save().unwrap();
    wait(&mut app);
    assert_eq!(fs::read_to_string(&path).unwrap(), "more before first save");
    assert!(!app.active().dirty());
    assert!(files::remote(Path::new(r"\\host\share\document.txt")));
    unsafe {
        DestroyWindow(app.w);
    }
    drop(app);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn folder_click_and_editor_tab_bounds() {
    unsafe {
        let dir =
            std::env::temp_dir().join(format!("mte-click-{}-{}", std::process::id(), files::now()));
        std::fs::create_dir(&dir).unwrap();
        let folder = dir.join("folder");
        std::fs::create_dir(&folder).unwrap();
        let file = dir.join("example.md");
        std::fs::write(&file, "# Text\n").unwrap();
        let mut a = test_app(&dir);
        a.blank().unwrap();
        a.browse(dir.clone()).unwrap();
        let click = |a: &mut App, path: &Path| {
            let i = a.entries.iter().position(|p| p == path).unwrap();
            let mut r: RECT = zeroed();
            SendMessageW(a.ui.list, LB_SETCURSEL, i, 0);
            SendMessageW(a.ui.list, LB_GETITEMRECT, i, (&mut r as *mut RECT) as isize);
            a.click_file((((r.top + 3) as isize) << 16) | 10).unwrap();
        };
        click(&mut a, &folder);
        assert!(a.tree.expanded.is_empty());
        assert!(a.active().path.is_none());
        click(&mut a, &file);
        assert_eq!(a.active().path.as_ref(), Some(&file));
        a.blank().unwrap();
        a.click_file((220 << 16) | 10).unwrap();
        assert!(a.active().path.is_none());
        click(&mut a, &file);
        assert_eq!(a.active().path.as_ref(), Some(&file));
        assert_eq!(a.tabs.len(), 2);
        a.command(PREVIEW).unwrap();
        for width in [980, 566, 1600] {
            MoveWindow(a.w, 0, 0, chrome::px(a.w, width), 620, 0);
            a.layout();
            let dc = GetDC(a.w);
            a.paint(dc);
            ReleaseDC(a.w, dc);
            let mut editor: RECT = zeroed();
            GetWindowRect(a.ed().hwnd, &mut editor);
            let mut preview: RECT = zeroed();
            GetWindowRect(a.preview.unwrap().hwnd, &mut preview);
            let mut count = 0;
            for (r, id) in &a.ui.zones {
                if *id >= TAB || matches!(*id, NEW | TABLIST) {
                    assert!(
                        r.left >= editor.left && r.right <= preview.left && r.right > r.left,
                        "width {width}, id {id}, {}...{} vs {}...{}",
                        r.left,
                        r.right,
                        editor.left,
                        preview.left
                    );
                    count += 1;
                }
            }
            assert!(count >= 3);
        }
        DestroyWindow(a.w);
        drop(a);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

// Exercise native notifications, posted refreshes and the same input dispatch
// as the running editor, using a private hidden window and a temporary profile.
#[test]
fn native_input_and_posted_selection_refresh() {
    unsafe {
        let dir = std::env::temp_dir().join(format!(
            "mte-events-{}-{}",
            std::process::id(),
            files::now()
        ));
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("test.py");
        std::fs::write(&file, "alpha = alpha + alpha\n").unwrap();
        let name = wide("MyTextEditor.Test.Input");
        let mut wc: WNDCLASSW = zeroed();
        wc.hInstance = GetModuleHandleW(null());
        wc.lpfnWndProc = Some(window);
        wc.lpszClassName = name.as_ptr();
        assert_ne!(RegisterClassW(&wc), 0);
        let w = CreateWindowExW(
            0,
            name.as_ptr(),
            null(),
            WS_POPUP | WS_CLIPCHILDREN,
            0,
            0,
            900,
            500,
            null_mut(),
            null_mut(),
            wc.hInstance,
            null(),
        );
        assert!(!w.is_null());
        let mut a = App::new(
            w,
            Store::new(dir.clone(), false).unwrap(),
            false,
            Instant::now(),
        )
        .unwrap();
        a.blank().unwrap();
        a.browse(dir.clone()).unwrap();
        let list = a.ui.list;
        let row = a.entries.iter().position(|p| p == &file).unwrap();
        let mut r: RECT = zeroed();
        SendMessageW(list, LB_GETITEMRECT, row, (&mut r as *mut RECT) as isize);
        APP.with_borrow_mut(|slot| *slot = Some(a));
        let drain = || {
            let mut m: MSG = zeroed();
            let mut n = 0;
            while PeekMessageW(&mut m, w, occurrences::REFRESH, EDITED, PM_REMOVE) != 0 {
                DispatchMessageW(&m);
                n += 1;
                assert!(n < 20, "Repeated refresh");
            }
        };
        let input = |hwnd, message, w_param, l_param| {
            let mut m: MSG = zeroed();
            m.hwnd = hwnd;
            m.message = message;
            m.wParam = w_param;
            m.lParam = l_param;
            dispatch_input(w, list, &m).unwrap();
            drain();
        };
        drain();
        let row_pt = (((r.top + 4) as isize) << 16) | 10;
        input(list, WM_LBUTTONDOWN, 1, row_pt);
        input(list, WM_LBUTTONUP, 0, row_pt);
        let ed = APP.with_borrow(|slot| {
            let a = slot.as_ref().unwrap();
            assert_eq!(a.active().path.as_ref(), Some(&file));
            a.ed()
        });
        let point = ed.send(SCI_POINTXFROMPOSITION, 0, 2)
            | ((ed.send(SCI_POINTYFROMPOSITION, 0, 2) + 5) << 16);
        // Simulate a native modal loop consuming a refresh while an app command is running.
        APP.with_borrow_mut(|_| {
            occurrences::schedule(w, false);
            drain();
        });
        for _ in 0..2 {
            input(ed.hwnd, WM_LBUTTONDOWN, 1, point);
            input(ed.hwnd, WM_LBUTTONUP, 0, point);
        }
        assert_eq!(occurrences::label(ed).as_deref(), Some("3 matches"));
        assert_ne!(ed.send(SCI_INDICATORVALUEAT, 8, 8), 0);
        assert_ne!(ed.send(SCI_INDICATORVALUEAT, 8, 16), 0);
        // Verify gold is actually painted in the second word's rectangle.
        let dc = CreateCompatibleDC(null_mut());
        let screen = GetDC(w);
        let bitmap = CreateCompatibleBitmap(screen, 900, 500);
        ReleaseDC(w, screen);
        let prev = SelectObject(dc, bitmap);
        SendMessageW(ed.hwnd, WM_PRINTCLIENT, dc as usize, PRF_CLIENT as isize);
        let left = ed.send(SCI_POINTXFROMPOSITION, 0, 8) as i32;
        let right = ed.send(SCI_POINTXFROMPOSITION, 0, 13) as i32;
        let gold = (left..right).any(|x| {
            (0..ed.query(SCI_TEXTHEIGHT) as i32).any(|y| {
                let pixel = GetPixel(dc, x, y);
                (pixel & 255) > 220 && ((pixel >> 8) & 255) > 135 && ((pixel >> 16) & 255) < 170
            })
        });
        SelectObject(dc, prev);
        DeleteObject(bitmap);
        DeleteDC(dc);
        assert!(gold, "Expected gold highlight on the other word");
        input(ed.hwnd, WM_LBUTTONDOWN, 1, point + 100);
        input(ed.hwnd, WM_LBUTTONUP, 0, point + 100);
        assert_eq!(ed.send(SCI_INDICATORVALUEAT, 8, 8), 0);
        ed.select(0, 0);
        input(ed.hwnd, WM_CHAR, b'"' as usize, 0);
        assert_eq!(ed.query(SCI_GETCURRENTPOS), 1);
        assert_eq!(
            occurrences::label(ed).as_deref(),
            Some("Match at Ln 1, Col 2")
        );
        input(ed.hwnd, WM_CHAR, b'x' as usize, 0);
        input(ed.hwnd, WM_CHAR, b'"' as usize, 0);
        assert!(ed.text().unwrap().starts_with("\"x\"alpha"));
        assert_eq!(ed.query(SCI_GETCURRENTPOS), 3);
        APP.with_borrow_mut(|slot| slot.take());
        DestroyWindow(w);
        UnregisterClassW(name.as_ptr(), wc.hInstance);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn phase5_tree_operations_protect_drafts_and_renames() {
    unsafe {
        let dir =
            std::env::temp_dir().join(format!("mte-tree5-{}-{}", std::process::id(), files::now()));
        let root = dir.join("test");
        std::fs::create_dir_all(&root).unwrap();
        let mut a = test_app(&dir);
        a.blank().unwrap();
        a.browse(root.clone()).unwrap();
        let select = |a: &App, path: &Path| {
            let i = a.entries.iter().position(|p| p == path).unwrap();
            SendMessageW(a.ui.list, LB_SETCURSEL, i, 0);
        };
        let name = |a: &mut App, id: usize, value: &str| -> Res<()> {
            a.command(id)?;
            SetWindowTextW(a.ui.name, wide(value).as_ptr());
            a.command(NAME_OK)
        };
        assert!(name(&mut a, NEW_FILE, "..\\escape").is_err());
        assert!(!dir.join("escape").exists());
        a.command(NAME_CANCEL).unwrap();
        name(&mut a, NEW_FOLDER, "Folder").unwrap();
        let folder = root.join("Folder");
        select(&a, &folder);
        name(&mut a, NEW_FILE, "one.txt").unwrap();
        let original = folder.join("one.txt");
        assert_eq!(a.active().path.as_ref(), Some(&original));
        a.ed().replace(0, 0, "unsaved");
        let other = folder.join("two.py");
        std::fs::write(&other, "other").unwrap();
        select(&a, &original);
        assert!(name(&mut a, RENAME, "two.py").is_err());
        assert_eq!(std::fs::read_to_string(&other).unwrap(), "other");
        a.command(NAME_CANCEL).unwrap();
        name(&mut a, RENAME, "one.py").unwrap();
        assert_eq!(a.active().lang, "Python");
        select(&a, &folder);
        name(&mut a, RENAME, "Renamed").unwrap();
        let renamed = root.join("Renamed");
        let path = renamed.join("one.py");
        assert_eq!(a.active().path.as_ref(), Some(&path));
        assert_eq!(a.store.prefs.recent[0], path);
        assert!(a.tree.expanded.contains(&renamed));
        assert_eq!(a.ed().text().unwrap(), "unsaved");
        assert!(a.active().dirty());
        assert!(
            a.delete_entry(&renamed, |_, _| panic!("protected draft"))
                .is_err()
        );
        a.command(SAVE).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "unsaved");
        a.delete_entry(&renamed, |_, _| Ok(false)).unwrap();
        assert!(path.exists());
        assert_eq!(a.active().path.as_ref(), Some(&path));
        // Substitute a private holding folder for the user's Windows Recycle Bin.
        a.delete_entry(&renamed, |_, p| {
            std::fs::rename(p, dir.join("removed")).unwrap();
            Ok(true)
        })
        .unwrap();
        assert!(a.entries.is_empty());
        assert!(a.active().path.is_none());
        assert!(a.store.prefs.recent.is_empty());
        DestroyWindow(a.w);
        drop(a);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn phase5_quick_note_pane_sizes_and_regex() {
    unsafe {
        let dir = std::env::temp_dir().join(format!(
            "mte-panes5-{}-{}",
            std::process::id(),
            files::now()
        ));
        std::fs::create_dir(&dir).unwrap();
        let mut a = test_app(&dir);
        a.blank().unwrap();
        a.command(NOTE).unwrap();
        assert!(a.active().note);
        assert!(!a.store.prefs.global_note);
        let ed = a.ed();
        ed.replace(0, 0, "alpha-27\r\nbeta-31");
        a.command(SHOWREPLACE).unwrap();
        a.command(REGEX).unwrap();
        SetWindowTextW(a.ui.find, wide(r"^(\w+)-(?<n>\d+)$").as_ptr());
        SetWindowTextW(a.ui.repl, wide("$n $1").as_ptr());
        ed.select(0, 0);
        a.command(NEXT).unwrap();
        assert_eq!(ed.query(SCI_GETSELECTIONEND), 8);
        a.command(REPLACE).unwrap();
        assert_eq!(ed.text().unwrap(), "27 alpha\r\nbeta-31");
        a.command(UNDO).unwrap();
        a.command(ALL).unwrap();
        assert_eq!(ed.text().unwrap(), "27 alpha\r\n31 beta");
        a.command(UNDO).unwrap();
        SetWindowTextW(a.ui.find, wide("[").as_ptr());
        assert!(a.command(ALL).is_err());
        assert_eq!(ed.text().unwrap(), "alpha-27\r\nbeta-31");
        a.command(HIDE).unwrap();
        a.browse(dir.clone()).unwrap();
        a.command(PREVIEW).unwrap();
        MoveWindow(a.w, 0, 0, px(a.w, 1080), px(a.w, 700), 0);
        a.layout();
        let point = |x: i32, y: i32| (y as isize) << 16 | x as isize;
        let mut list: RECT = zeroed();
        GetWindowRect(a.ui.list, &mut list);
        a.handle(WM_LBUTTONDOWN, 1, point(list.right + 2, list.top + 10))
            .unwrap();
        assert!(a.resizing == Some(chrome::Divider::Tree));
        a.handle(WM_MOUSEMOVE, 1, point(px(a.w, 300), 120)).unwrap();
        a.handle(WM_LBUTTONUP, 0, point(px(a.w, 300), 120)).unwrap();
        assert!(a.store.prefs.folder_width > 295);
        a.resize_pane(
            chrome::Divider::Preview,
            POINT {
                x: px(a.w, 800),
                y: 100,
            },
        );
        assert!(a.store.prefs.preview_share < 400);
        a.resize_pane(
            chrome::Divider::Results,
            POINT {
                x: 200,
                y: px(a.w, 400),
            },
        );
        let sizes = |a: &App| {
            let p = &a.store.prefs;
            (p.folder_width, p.preview_share, p.result_height)
        };
        let saved = sizes(&a);
        assert!(saved.2 > 260);
        a.persist().unwrap();
        DestroyWindow(a.w);
        drop(a);
        let mut b = test_app(&dir);
        b.restore();
        assert_eq!(sizes(&b), saved);
        assert!(b.active().note);
        assert_eq!(b.ed().text().unwrap(), "alpha-27\r\nbeta-31");
        b.command(RESET_PANES).unwrap();
        assert_eq!(sizes(&b), (226, 500, 174));
        DestroyWindow(b.w);
        drop(b);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn phase6_offline_recovery_and_reconnect() {
    use std::{fs, time::Duration};
    let root = std::env::temp_dir().join(format!(
        "mte-disconnect-{}-{}",
        std::process::id(),
        files::now()
    ));
    let share = root.join("share");
    let detached = root.join("offline");
    fs::create_dir_all(&share).unwrap();
    let path = share.join("plan.txt");
    fs::write(&path, "before\r\n").unwrap();
    let mut a = test_app(&root);
    a.store.prefs.restore = false;
    a.open(&path, true).unwrap();
    fs::rename(&share, &detached).unwrap();
    for _ in 0..250 {
        a.poll_disk().unwrap();
        if a.active().disk.offline {
            break;
        }
        std::thread::sleep(Duration::from_millis(8));
    }
    assert!(a.active().disk.offline);
    a.persist().unwrap();
    let data: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join("session.json")).unwrap()).unwrap();
    assert_eq!(data["documents"][0]["draft"], "before\r\n");
    a.ed().replace(0, 6, "local draft");
    assert!(a.save(false).is_err());
    assert_eq!(a.ed().text().unwrap(), "local draft\r\n");
    assert!(a.active().dirty());
    unsafe {
        DestroyWindow(a.w);
    }
    drop(a);
    let mut b = test_app(&root);
    b.restore();
    assert_eq!(b.ed().text().unwrap(), "local draft\r\n");
    assert!(b.active().dirty());
    fs::rename(&detached, &share).unwrap();
    fs::write(&path, "other author").unwrap();
    assert!(b.save(false).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "other author");
    assert_eq!(b.ed().text().unwrap(), "local draft\r\n");
    fs::write(&path, "before\r\n").unwrap();
    b.queue_save().unwrap();
    for _ in 0..250 {
        b.poll_disk().unwrap();
        if !b.writing() {
            break;
        }
        std::thread::sleep(Duration::from_millis(8));
    }
    assert!(!b.writing() && !b.active().dirty());
    assert_eq!(fs::read_to_string(&path).unwrap(), "local draft\r\n");
    unsafe {
        DestroyWindow(b.w);
    }
    drop(b);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn phase6_draft_survives_process_exit() {
    use std::fs;
    const KEY: &str = "MTE_CHECKPOINT_CHILD_DIR";
    if let Some(dir) = std::env::var_os(KEY) {
        let mut a = test_app(Path::new(&dir));
        a.blank().unwrap();
        a.ed().replace(0, 0, "quick draft\nwith a second line");
        a.persist().unwrap();
        // No WM_CLOSE, graceful exit or Rust destructors.
        std::process::exit(75);
    }
    let dir =
        std::env::temp_dir().join(format!("mte-exit-{}-{}", std::process::id(), files::now()));
    fs::create_dir(&dir).unwrap();
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "smoke::phase6_draft_survives_process_exit"])
        .env(KEY, &dir)
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(75));
    let mut b = test_app(&dir);
    b.restore();
    assert_eq!(b.ed().text().unwrap(), "quick draft\nwith a second line");
    assert!(b.active().dirty());
    unsafe {
        DestroyWindow(b.w);
    }
    drop(b);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn phase6_encoding_and_eol_matrix() {
    use std::fs;
    let dir = std::env::temp_dir().join(format!("mte-enc-{}-{}", std::process::id(), files::now()));
    fs::create_dir(&dir).unwrap();
    let mut app = test_app(&dir);
    for (i, encoding) in files::FORMATS.iter().enumerate() {
        for (j, eol) in ["\r\n", "\r", "\n"].iter().enumerate() {
            let file = dir.join(format!("enc{i}-{j}.txt"));
            let s = format!("caf\u{e9}{eol}line{eol}");
            fs::write(&file, files::encode(&s, encoding).unwrap()).unwrap();
            app.open(&file, true).unwrap();
            assert_eq!(app.active().encoding, *encoding);
            assert_eq!(app.ed().query(SCI_GETEOLMODE), j as isize);
            app.ed().replace(0, 0, "modified ");
            app.save(false).unwrap();
            assert_eq!(
                fs::read(&file).unwrap(),
                files::encode(&format!("modified {s}"), encoding).unwrap()
            );
        }
    }
    unsafe {
        DestroyWindow(app.w);
    }
    drop(app);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn phase6_large_folder_search_and_theme() {
    use std::fs;
    let dir =
        std::env::temp_dir().join(format!("mte-list-{}-{}", std::process::id(), files::now()));
    let folder = dir.join("fixtures");
    fs::create_dir_all(&folder).unwrap();
    for i in 0..1200 {
        fs::write(folder.join(format!("f{i:04}.txt")), "needle in a file\n").unwrap();
    }
    let mut app = test_app(&dir);
    app.blank().unwrap();
    let started = Instant::now();
    app.browse(folder.clone()).unwrap();
    let returned = started.elapsed();
    while app.tree.loading.is_some() && started.elapsed().as_secs() < 20 {
        std::thread::sleep(std::time::Duration::from_millis(5));
        app.poll_tree();
    }
    assert_eq!(app.entries.len(), 1200);
    let listed = started.elapsed();
    let q = search::Query {
        find: "needle".into(),
        replace: String::new(),
        case: false,
        word: true,
        regex: false,
        preview_changes: false,
    };
    let results =
        search::folder(folder.clone(), q, Default::default(), Default::default()).unwrap();
    assert_eq!(results.rows.len(), 1200);
    assert!(results.apply(&[]).is_err());
    eprintln!(
        "1200 files: browse returned {returned:?}, listed {listed:?}, search {:?}",
        started.elapsed() - listed
    );
    app.open(&folder.join("f0600.txt"), true).unwrap();
    app.ed().replace(0, 0, "changed ");
    for _ in 0..2 {
        app.command(THEME).unwrap();
        app.ui.rescale(app.w);
        unsafe {
            let face = SendMessageW(app.ui.list, LB_GETITEMDATA, 600, 0);
            assert_ne!(face, 0);
            let mut f: LOGFONTW = zeroed();
            assert_ne!(
                GetObjectW(
                    face as HFONT,
                    size_of::<LOGFONTW>() as i32,
                    (&mut f as *mut LOGFONTW).cast()
                ),
                0
            );
            assert_eq!(f.lfWeight, 700);
        }
        assert_eq!(app.ed().text().unwrap(), "changed needle in a file\n");
    }
    unsafe {
        DestroyWindow(app.w);
    }
    drop(app);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn phase6_distant_jump_styles_in_idle_time() {
    use std::{fs, time::Duration};
    let dir =
        std::env::temp_dir().join(format!("mte-jump-{}-{}", std::process::id(), files::now()));
    fs::create_dir(&dir).unwrap();
    let mut app = test_app(&dir);
    let block = "def example(x):\n    # comment\n    return x + 12\n";
    let text = block.repeat(70000);
    app.add(
        Some(dir.join("large.py")),
        &text,
        files::UTF8,
        String::new(),
        false,
    )
    .unwrap();
    app.layout();
    let ed = app.ed();
    let target = text.len() - block.len();
    unsafe {
        render_check::palette(ed);
        ed.send(SCI_GOTOPOS, target, 0);
        render_check::palette(ed);
        assert_eq!(ed.line(), 69999 * 3);
        assert!(
            ed.query(SCI_GETENDSTYLED) < target as isize,
            "Jump blocked on the entire lexer pass"
        );
        // Allow the control's real idle timer to complete the visible lines.
        let start = Instant::now();
        let mut msg: MSG = zeroed();
        while ed.query(SCI_GETENDSTYLED) <= target as isize
            && start.elapsed() < Duration::from_secs(10)
        {
            if PeekMessageW(&mut msg, ed.hwnd, 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&msg);
            } else {
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        assert_eq!(
            ed.send(SCI_GETSTYLEAT, target, 0),
            5,
            "Python keyword at destination"
        );
        DestroyWindow(app.w);
    }
    drop(app);
    fs::remove_dir_all(dir).unwrap();
}
