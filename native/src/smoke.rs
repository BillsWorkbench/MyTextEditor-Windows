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
