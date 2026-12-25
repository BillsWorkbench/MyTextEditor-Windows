use super::*;
#[test]
fn native_workspace_roundtrip() {
    unsafe {
        let dir =
            std::env::temp_dir().join(format!("mte-ui-{}-{}", std::process::id(), files::now()));
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("example.md");
        std::fs::write(&file, b"\xef\xbb\xbf# Alpha\r\nAlpha example\r\n").unwrap();
        let new = || {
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
            let store = Store::new(dir.clone(), false).unwrap();
            App::new(w, store, false, Instant::now()).unwrap()
        };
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
