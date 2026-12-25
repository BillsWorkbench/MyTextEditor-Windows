use super::*;
use serde_json::{Value, json};
use std::{fs, path::PathBuf};

pub struct Tab {
    pub ed: Editor,
    pub path: Option<PathBuf>,
    pub identity: Option<String>,
    pub encoding: String,
    pub hash: String,
    pub forced: bool,
    pub lang: &'static str,
    pub number: usize,
    pub preview: bool,
    pub pinned: bool,
    pub note: bool,
    pub disk: disk::Disk,
}
impl Tab {
    pub fn ready_to_save(&self) -> Res<()> {
        if self.disk.pending.is_some() {
            return Err("Wait for the file to finish opening before saving.".into());
        }
        if self.disk.saving.is_some() {
            return Err("A network save is in progress. Wait for it to finish.".into());
        }
        Ok(())
    }
    pub fn dirty(&self) -> bool {
        self.forced || self.ed.query(SCI_GETMODIFY) != 0
    }
    pub fn title(&self) -> String {
        self.path.as_deref().map(files::name).unwrap_or_else(|| {
            if self.note {
                format!("Quick Note {}", self.number)
            } else {
                format!("Untitled {}", self.number)
            }
        })
    }
    pub fn apply(&self, p: &Prefs) -> Res<()> {
        self.ed.syntax(self.lang, p.dark)?;
        self.ed.send(SCI_SETZOOM, p.zoom as usize, 0);
        self.ed.send(SCI_SETTABWIDTH, p.indent, 0);
        self.ed.send(SCI_SETUSETABS, p.tabs as usize, 0);
        self.ed.send(SCI_SETCARETLINEVISIBLE, p.current as usize, 0);
        self.ed.send(SCI_SETVIEWWS, p.spaces as usize, 0);
        self.ed.send(SCI_SETTABINDENTS, 1, 0);
        self.ed.send(SCI_SETBACKSPACEUNINDENTS, 1, 0);
        self.ed.send(SCI_SETSCROLLWIDTH, 1, 0);
        self.ed.send(SCI_SETSCROLLWIDTHTRACKING, 1, 0);
        Ok(())
    }
}
pub struct Prefs {
    pub dark: bool,
    pub global_note: bool,
    pub folder_width: i32,
    pub preview_share: i32,
    pub result_height: i32,
    pub indent: usize,
    pub autoindent: bool,
    pub tabs: bool,
    pub zoom: i32,
    pub current: bool,
    pub spaces: bool,
    pub restore: bool,
    pub updates: bool,
    pub recent: Vec<PathBuf>,
}
impl Prefs {
    fn read(v: &Value) -> Self {
        let flag = |key: &str| v[key].as_bool().unwrap_or(false);
        Self {
            dark: flag("dark"),
            global_note: flag("global_note"),
            folder_width: v["folder_width"].as_i64().unwrap_or(226).clamp(144, 2000) as i32,
            preview_share: v["preview_share"].as_i64().unwrap_or(500).clamp(100, 900) as i32,
            result_height: v["result_height"].as_i64().unwrap_or(174).clamp(80, 2000) as i32,
            autoindent: v["autoindent"].as_bool().unwrap_or(true),
            indent: if v["indent"] == 2 { 2 } else { 4 },
            tabs: flag("tabs"),
            zoom: v["zoom"].as_i64().unwrap_or(0).clamp(-5, 22) as i32,
            current: flag("current"),
            spaces: flag("spaces"),
            restore: v["restore"].as_bool().unwrap_or(true),
            updates: v["updates"].as_bool().unwrap_or(true),
            recent: v["recent"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|x| x.as_str().map(PathBuf::from))
                .take(12)
                .collect(),
        }
    }
    fn json(&self) -> Value {
        json!({"global_note":self.global_note,"folder_width":self.folder_width,"preview_share":self.preview_share,"result_height":self.result_height,"autoindent":self.autoindent,"dark":self.dark,"indent":self.indent,"tabs":self.tabs,"zoom":self.zoom,"current":self.current,"spaces":self.spaces,"restore":self.restore,"updates":self.updates,"recent":self.recent})
    }
}
pub struct Store {
    pub dir: PathBuf,
    pub prefs: Prefs,
    pub initial: Value,
    recovery_notice: Option<String>,
    _lock: Option<fs::File>,
}
impl Store {
    pub fn new(dir: PathBuf, temporary: bool) -> Res<Self> {
        let mut data = Value::Null;
        let mut lock = None;
        let mut recovery_notice = None;
        if !temporary {
            fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let file = fs::OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .open(dir.join("session.lock"))
                .map_err(|e| e.to_string())?;
            file.try_lock().map_err(|_|"MyTextEditor is already open. Use Ctrl+O or drop your files on the existing window.")?;
            lock = Some(file);
            let path = dir.join("session.json");
            for candidate in [path, dir.join("session.previous.json")] {
                if !candidate.try_exists().map_err(|e| e.to_string())? {
                    continue;
                }
                let raw = fs::read(&candidate).map_err(|e| e.to_string())?;
                match serde_json::from_slice::<Value>(&raw) {
                    Ok(v)
                        if v["documents"].as_array().is_some_and(|rows| {
                            rows.iter().all(|row| {
                                row.is_object()
                                    && (row["draft"].is_null()
                                        || row["draft"].as_str().is_some_and(|s| !s.contains('\0')))
                                    && (row["path"].is_null()
                                        || row["path"].as_str().is_some_and(|s| {
                                            !s.contains('\0') && Path::new(s).is_absolute()
                                        }))
                            })
                        }) && v["prefs"].is_object() =>
                    {
                        if candidate.ends_with("session.previous.json") {
                            recovery_notice = Some(
                                "Recovered the previous session. Check recent edits before saving."
                                    .into(),
                            );
                        }
                        data = v;
                        break;
                    }
                    _ => {
                        recovery_notice=Some("Could not restore a session. Damaged checkpoints were kept in the recovery folder.".into());
                        let damaged =
                            format!("damaged-{}-{}", files::now(), files::name(&candidate));
                        fs::rename(candidate, dir.join(damaged)).map_err(|e| e.to_string())?;
                    }
                }
            }
        }
        let prefs = Prefs::read(&data["prefs"]);
        Ok(Self {
            dir,
            prefs,
            initial: data,
            recovery_notice,
            _lock: lock,
        })
    }
    pub fn persist(&self, app: &App) -> Res<()> {
        if self._lock.is_none() {
            return Ok(());
        }
        use std::io::{BufWriter, Write};
        let path = self.dir.join("session.json");
        let previous = self.dir.join("session.previous.json");
        files::checkpoint(&path, &previous, |stage| {
            let mut out = BufWriter::with_capacity(64 * 1024, stage);
            let mut count = 0;
            let mut stored_index = 0;
            out.write_all(b"{\"documents\":[")
                .map_err(|e| e.to_string())?;
            for (i, tab) in app.tabs.iter().enumerate() {
                let draft = tab.dirty() || (tab.disk.offline && tab.disk.pending.is_none());
                if !self.prefs.restore && !draft && !tab.pinned {
                    continue;
                }
                if i <= app.index {
                    stored_index = count;
                }
                if count > 0 {
                    out.write_all(b",").map_err(|e| e.to_string())?;
                }
                count += 1;
                let view = tab
                    .disk
                    .pending
                    .unwrap_or_else(|| disk::View::current(tab.ed));
                let mut item = json!({"path":tab.path,"encoding":tab.encoding,"hash":tab.hash,
                    "eol":tab.ed.query(SCI_GETEOLMODE),"pinned":tab.pinned,"note":tab.note,
                    "x":view.x,"pos":view.pos,"line":view.top,"preview":tab.preview});
                if draft {
                    item["draft"] = Value::String(tab.ed.text()?);
                }
                serde_json::to_writer(&mut out, &item).map_err(|e| e.to_string())?;
            }
            let rest = json!({"prefs":self.prefs.json(),"active":stored_index,"window":navigation::geometry(app.w),
                "side":app.side,"expanded":self.prefs.restore.then_some(&app.tree.expanded),
                "folder":app.folder.as_ref().filter(|_|self.prefs.restore)});
            let tail = serde_json::to_vec(&rest).map_err(|e| e.to_string())?;
            out.write_all(b"],")
                .and_then(|_| out.write_all(&tail[1..]))
                .and_then(|_| out.flush())
                .map_err(|e| e.to_string())
        })
    }
}
impl App {
    pub fn active(&self) -> &Tab {
        &self.tabs[self.index]
    }
    pub fn ed(&self) -> Editor {
        self.active().ed
    }
    pub fn paths(&self) -> Vec<PathBuf> {
        self.tabs.iter().filter_map(|t| t.path.clone()).collect()
    }
    pub fn remember(&mut self, p: &Path) {
        let list = &mut self.store.prefs.recent;
        list.retain(|x| !x.as_os_str().eq_ignore_ascii_case(p.as_os_str()));
        list.insert(0, p.to_owned());
        list.truncate(12);
    }
    pub fn persist(&self) -> Res<()> {
        self.store.persist(self)
    }
    pub fn restore(&mut self) {
        let data = self.store.initial.take();
        if let Some(folder) = data["folder"]
            .as_str()
            .map(PathBuf::from)
            .filter(|f| f.is_absolute())
        {
            self.folder = Some(folder);
            self.tree.expanded =
                serde_json::from_value(data["expanded"].clone()).unwrap_or_default();
        }
        let mut missing = 0;
        let active = data["active"].as_u64().unwrap_or(0) as usize;
        let mut restored_index = 0;
        for (i, item) in data["documents"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            let p = item["path"].as_str().map(PathBuf::from);
            let draft = item["draft"].as_str();
            let res = if let Some(s) = draft {
                self.add(
                    p,
                    s,
                    item["encoding"].as_str().unwrap_or(files::UTF8),
                    item["hash"].as_str().unwrap_or("").into(),
                    true,
                )
            } else if let Some(path) = p {
                self.open(&path, false)
            } else {
                self.blank()
            };
            if res.is_err() {
                missing += 1;
                continue;
            }
            let ed = self.ed();
            if i <= active {
                restored_index = self.index;
            }
            if draft.is_some() {
                if let Some(eol) = item["eol"].as_u64().filter(|v| *v <= 2) {
                    ed.send(SCI_SETEOLMODE, eol as usize, 0);
                }
            }
            let view = disk::View {
                pos: item["pos"].as_u64().unwrap_or(0) as usize,
                top: item["line"].as_u64().unwrap_or(0) as usize,
                x: item["x"].as_u64().unwrap_or(0) as usize,
                selection: 0,
            };
            if self.active().disk.pending.is_some() {
                self.tabs[self.index].disk.pending = Some(view);
            } else {
                view.apply(ed);
            }
            self.tabs[self.index].note = item["note"].as_bool().unwrap_or(false);
            self.tabs[self.index].pinned = item["pinned"].as_bool().unwrap_or(false);
            self.tabs[self.index].preview = item["preview"].as_bool().unwrap_or(false);
        }
        if !self.tabs.is_empty() {
            self.switch(restored_index);
        }
        if let Some(folder) = self.folder.clone() {
            self.side = data["side"].as_bool().unwrap_or(true);
            if self.side && self.browse(folder).is_err() {
                self.side = false;
            }
        }
        if let Some(message) = self.store.recovery_notice.take() {
            self.notice = message;
        }
        if missing > 0 {
            self.notice = format!(
                "{missing} files could not be restored. Check their locations or reconnect the drive."
            );
        }
    }
    pub fn add(
        &mut self,
        path: Option<PathBuf>,
        text: &str,
        enc: &str,
        hash: String,
        forced: bool,
    ) -> Res<()> {
        let ed = unsafe { Editor::new(self.w)? };
        self.serial += 1;
        let lang = path.as_deref().map(language::language).unwrap_or("Text");
        let tab = Tab {
            ed,
            identity: path.as_deref().map(files::identity),
            path,
            encoding: enc.into(),
            hash,
            forced,
            lang,
            number: self.serial,
            preview: false,
            pinned: false,
            note: false,
            disk: Default::default(),
        };
        if let Err(e) = tab
            .apply(&self.store.prefs)
            .and_then(|_| ed.initial_text(text))
        {
            unsafe {
                DestroyWindow(ed.hwnd);
            }
            return Err(e);
        }
        self.tabs.push(tab);
        self.switch(self.tabs.len() - 1);
        Ok(())
    }
    pub fn blank(&mut self) -> Res<()> {
        self.add(None, "", files::UTF8, String::new(), false)
    }
    pub fn open(&mut self, p: &Path, remember: bool) -> Res<()> {
        let p = std::path::absolute(p).map_err(|e| e.to_string())?;
        let network = !self.bench && files::remote(&p);
        if !network && p.is_dir() {
            if !remember {
                return Err("The document path is now a folder.".into());
            }
            return self.browse(p);
        }
        let identity = files::identity(&p);
        if let Some(i) = self.tabs.iter().position(|t| {
            t.identity.as_ref() == Some(&identity)
                || t.path
                    .as_ref()
                    .is_some_and(|q| q.as_os_str().eq_ignore_ascii_case(p.as_os_str()))
        }) {
            self.switch(i);
            return Ok(());
        }
        let start = Instant::now();
        // Use metadata captured before reading. An edit racing the read is
        // detected by the next poll without hashing every fresh file twice.
        let stamp = if network { None } else { disk::stamp(&p) };
        let (text, enc, hash) = if network {
            (String::new(), files::UTF8, String::new())
        } else {
            files::read(&p)?
        };
        let reuse = remember
            && self.tabs.len() == 1
            && self.active().path.is_none()
            && !self.active().pinned
            && !self.active().dirty()
            && self.ed().query(SCI_GETLENGTH) == 0;
        self.add(Some(p.clone()), &text, enc, hash, false)?;
        self.tabs[self.index].disk.stamp = stamp;
        if network {
            let tab = &mut self.tabs[self.index];
            tab.ed.send(SCI_SETREADONLY, 1, 0);
            tab.disk.pending = Some(disk::View::default());
            tab.check_disk(false);
        }
        if reuse {
            let old = self.tabs.remove(0);
            self.index = 0;
            unsafe {
                DestroyWindow(old.ed.hwnd);
            }
        }
        if remember {
            self.remember(&p);
        }
        self.open_us = start.elapsed().as_micros();
        Ok(())
    }
    pub fn switch(&mut self, i: usize) {
        if i >= self.tabs.len() {
            return;
        }
        self.index = i;
        let ed = self.ed();
        let previous = ACTIVE.replace(ed.hwnd);
        if previous != ed.hwnd && self.tabs.iter().any(|t| t.ed.hwnd == previous) {
            unsafe {
                ShowWindow(previous, SW_HIDE);
            }
        }
        self.notice.clear();
        self.layout();
        unsafe {
            ShowWindow(ed.hwnd, SW_SHOW);
            SetFocus(ed.hwnd);
        }
        occurrences::schedule(self.w, true);
        self.update_indicators();
        self.preview_later();
    }
    pub fn save(&mut self, save_as: bool) -> Res<bool> {
        self.active().ready_to_save()?;
        let original = self.active().path.clone();
        let path = if original.is_none() || save_as {
            let Some(p) = dialogs::file(self.w, true, original.as_deref())?
                .into_iter()
                .next()
            else {
                return Ok(false);
            };
            p
        } else {
            original.clone().unwrap()
        };
        if self
            .tabs
            .iter()
            .enumerate()
            .any(|(i, t)| i != self.index && t.path.as_ref().is_some_and(|p| files::same(p, &path)))
        {
            return Err("That file is open in another tab.".into());
        }
        let expected = if original.as_ref().is_some_and(|p| files::same(p, &path)) {
            self.active().hash.clone()
        } else if path.exists() {
            files::digest(&fs::read(&path).map_err(|e| e.to_string())?)
        } else {
            String::new()
        };
        let data = files::encode(&self.ed().text()?, &self.active().encoding)?;
        if files::remote(&path) {
            self.persist()?;
        }
        if let Err(e) = files::atomic(&path, &data, Some(&expected), None) {
            self.persist()?;
            return Err(format!(
                "{e}\n\nYour local draft is preserved. Use Save As to choose another location."
            ));
        }
        let tab = &mut self.tabs[self.index];
        tab.disk = Default::default();
        tab.hash = files::digest(&data);
        tab.identity = Some(files::identity(&path));
        tab.path = Some(path.clone());
        tab.note = false;
        tab.forced = false;
        tab.ed.query(SCI_SETSAVEPOINT);
        let lang = language::language(&path);
        if lang != tab.lang {
            tab.lang = lang;
            tab.apply(&self.store.prefs)?;
        }
        self.remember(&path);
        self.update_indicators();
        self.notice = "Saved".into();
        self.persist()?;
        Ok(true)
    }
    pub fn close_tab(&mut self) -> Res<()> {
        if self.active().disk.saving.is_some() {
            return Err("Wait for this network save before closing the tab.".into());
        }
        if self.active().dirty() {
            match dialog(
                self.w,
                &format!(
                    "Save changes to {} before closing?\n\nNo discards the draft.",
                    self.active().title()
                ),
                MB_YESNOCANCEL | MB_ICONWARNING,
            ) {
                IDYES => {
                    if !self.save(false)? {
                        return Ok(());
                    }
                }
                IDNO => {}
                _ => return Ok(()),
            }
        }
        if self.tabs.len() == 1 {
            self.blank()?;
            self.index = 0;
        }
        let tab = self.tabs.remove(self.index);
        unsafe {
            DestroyWindow(tab.ed.hwnd);
        }
        self.switch(self.index.min(self.tabs.len() - 1));
        self.persist()
    }
    pub fn exit(&mut self) -> Res<bool> {
        if self.writing() {
            return Err("Wait for network saves to finish before exiting.".into());
        }
        if self.tabs.iter().any(Tab::dirty) {
            match dialog(
                self.w,
                "Save changes to disk before exiting?\n\nYes saves all changes. No keeps unsaved drafts in your local recovery session. Cancel returns to the editor.",
                MB_YESNOCANCEL | MB_ICONQUESTION,
            ) {
                IDYES => {
                    if !self.save_all()? {
                        return Ok(false);
                    }
                }
                IDNO => {}
                _ => return Ok(false),
            }
        }
        self.persist()?;
        Ok(true)
    }
    pub fn save_all(&mut self) -> Res<bool> {
        if self.writing() {
            return Err("A network save is still in progress.".into());
        }
        let active = self.index;
        for i in 0..self.tabs.len() {
            if self.tabs[i].dirty() {
                self.switch(i);
                if !self.save(false)? {
                    return Ok(false);
                }
            }
        }
        self.switch(active);
        Ok(true)
    }
}
