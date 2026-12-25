//! Background checks never own an editor pointer. Results belong to the tab
//! that requested them and are dropped when that tab is closed or saved.
use super::*;
use std::{
    fs,
    time::{Duration, SystemTime},
};
pub const WATCH: usize = 320;
type Stamp = (u64, SystemTime);
type Contents = (String, &'static str, String);
enum Read {
    Directory,
    Unchanged,
    File(Option<Stamp>, Contents),
}
#[derive(Clone, Copy, Default)]
pub struct View {
    pub pos: usize,
    pub top: usize,
    pub x: usize,
    pub selection: usize,
}
impl View {
    pub fn current(ed: Editor) -> Self {
        Self {
            pos: ed.query(SCI_GETCURRENTPOS) as usize,
            top: ed
                .send(
                    SCI_DOCLINEFROMVISIBLE,
                    ed.query(SCI_GETFIRSTVISIBLELINE) as usize,
                    0,
                )
                .max(0) as usize,
            x: ed.query(SCI_GETXOFFSET) as usize,
            selection: 0,
        }
    }
    pub fn apply(self, ed: Editor) {
        let len = ed.query(SCI_GETLENGTH) as usize;
        let mut pos = self.pos.min(len);
        while pos > 0 && ed.send(SCI_GETCHARAT, pos, 0) & 0xc0 == 0x80 {
            pos -= 1;
        }
        ed.send(SCI_GOTOPOS, pos, 0);
        ed.send(
            SCI_SETFIRSTVISIBLELINE,
            self.top.min(ed.query(SCI_GETLINECOUNT) as usize),
            0,
        );
        ed.send(SCI_SETXOFFSET, self.x, 0);
        if self.selection > 0 {
            ed.select(pos, pos.saturating_add(self.selection).min(len));
        }
    }
}
#[derive(Default)]
pub struct Disk {
    pub saving: Option<Receiver<Res<String>>>,
    pub pending: Option<View>,
    pub offline: bool,
    pub stamp: Option<Stamp>,
    seen: Option<String>,
    job: Option<Receiver<Res<Read>>>,
    last: Option<Instant>,
    manual: bool,
}
pub fn stamp(path: &Path) -> Option<Stamp> {
    let meta = fs::metadata(path).ok()?;
    Some((meta.len(), meta.modified().ok()?))
}
fn read(path: &Path, previous: Option<Stamp>) -> Res<Read> {
    let meta = fs::metadata(path).map_err(|e| format!("{}\n{e}", path.display()))?;
    if meta.is_dir() {
        return Ok(Read::Directory);
    }
    let stamp = meta.modified().ok().map(|time| (meta.len(), time));
    if stamp.is_some() && stamp == previous {
        return Ok(Read::Unchanged);
    }
    Ok(Read::File(stamp, files::read(path)?))
}
impl Tab {
    pub fn check_disk(&mut self, manual: bool) {
        if self.disk.saving.is_some() {
            return;
        }
        let Some(path) = self.path.clone() else {
            return;
        };
        if self.disk.job.is_some() {
            if manual {
                self.disk.manual = true;
            }
            return;
        }
        if !manual
            && self.disk.last.is_some_and(|t| {
                t.elapsed() < Duration::from_secs(if self.disk.offline { 10 } else { 3 })
            })
        {
            return;
        }
        let stamp = if manual || self.disk.pending.is_some() {
            None
        } else {
            self.disk.stamp
        };
        let (send, rx) = std::sync::mpsc::channel();
        self.disk.job = Some(rx);
        self.disk.manual = manual;
        self.disk.last = Some(Instant::now());
        std::thread::spawn(move || {
            let _ = send.send(read(&path, stamp));
        });
    }
    pub fn load_disk(&mut self, (s, encoding, hash): Contents) -> Res<()> {
        let ed = self.ed;
        let view = self.disk.pending.unwrap_or_else(|| View::current(ed));
        ed.send(SCI_SETREADONLY, 0, 0);
        ed.initial_text(&s)?;
        self.encoding = encoding.into();
        self.hash = hash;
        self.forced = false;
        self.disk.pending = None;
        self.disk.seen = None;
        view.apply(ed);
        Ok(())
    }
}
impl App {
    // Keep the disk write separate from the live editor. A save completing
    // after more typing must never clear the unsaved indicator for newer text.
    pub fn queue_save(&mut self) -> Res<()> {
        self.active().ready_to_save()?;
        let path = self
            .active()
            .path
            .clone()
            .ok_or("Choose a file name first.")?;
        let expected = self.active().hash.clone();
        let data = files::encode(&self.ed().text()?, &self.active().encoding)?;
        self.persist()?;
        let (tx, rx) = std::sync::mpsc::channel();
        self.tabs[self.index].disk = Disk {
            saving: Some(rx),
            ..Default::default()
        };
        std::thread::spawn(move || {
            let result =
                files::atomic(&path, &data, Some(&expected), None).map(|_| files::digest(&data));
            let _ = tx.send(result);
        });
        Ok(())
    }
    pub fn writing(&self) -> bool {
        self.tabs.iter().any(|t| t.disk.saving.is_some())
    }
    fn finish_writes(&mut self) -> Res<()> {
        for i in 0..self.tabs.len() {
            let tab = &mut self.tabs[i];
            let Some(rx) = &tab.disk.saving else { continue };
            let result = match rx.try_recv() {
                Err(std::sync::mpsc::TryRecvError::Empty) => continue,
                Err(_) => Err("Network save stopped.".into()),
                Ok(value) => value,
            };
            tab.disk.saving = None;
            match result {
                Ok(hash) => {
                    tab.hash = hash;
                    let matches = tab
                        .ed
                        .text()
                        .and_then(|s| files::encode(&s, &tab.encoding))
                        .is_ok_and(|bytes| files::digest(&bytes) == tab.hash);
                    tab.forced = !matches;
                    if matches {
                        tab.ed.query(SCI_SETSAVEPOINT);
                    }
                    if i == self.index && matches {
                        self.notice = "Saved".into();
                    }
                }
                Err(e) => {
                    let message = format!(
                        "Could not save {}.\n\n{e}\n\nYour draft is local. Try Save As to another location.",
                        tab.title()
                    );
                    self.persist()?;
                    error(self.w, &message);
                }
            }
            self.update_indicators();
            self.persist()?;
            unsafe {
                InvalidateRect(self.w, null(), 0);
            }
        }
        Ok(())
    }
    pub fn poll_disk(&mut self) -> Res<()> {
        self.finish_writes()?;
        self.poll_tree();
        if self.tabs.is_empty() {
            return Ok(());
        }
        self.tabs[self.index].check_disk(false);
        for i in 0..self.tabs.len() {
            let tab = &mut self.tabs[i];
            if i != self.index && tab.disk.pending.is_none() {
                continue;
            }
            let Some(rx) = &tab.disk.job else { continue };
            let result = match rx.try_recv() {
                Err(std::sync::mpsc::TryRecvError::Empty) => continue,
                Err(_) => Err("File check stopped".into()),
                Ok(value) => value,
            };
            tab.disk.job = None;
            let manual = std::mem::take(&mut tab.disk.manual);
            let was_offline = tab.disk.offline;
            tab.disk.offline = result.is_err();
            match result {
                Err(e) => {
                    tab.disk.stamp = None;
                    if !was_offline && tab.disk.pending.is_none() {
                        self.snapshot_later();
                    }
                    if manual {
                        error(self.w, &e);
                    }
                }
                Ok(Read::Directory) if tab.disk.pending.is_some() => {
                    let folder = tab.path.clone().unwrap();
                    let removed = self.tabs.remove(i);
                    unsafe {
                        DestroyWindow(removed.ed.hwnd);
                    }
                    if self.tabs.is_empty() {
                        self.blank()?;
                    }
                    self.switch(
                        self.index
                            .saturating_sub((i < self.index) as usize)
                            .min(self.tabs.len() - 1),
                    );
                    self.browse(folder)?;
                    self.snapshot_later();
                    return Ok(());
                }
                Ok(Read::Directory) => {
                    tab.disk.offline = true;
                    tab.disk.stamp = None;
                    if !was_offline {
                        self.snapshot_later();
                    }
                }
                Ok(Read::Unchanged) => {
                    if manual {
                        tab.check_disk(true);
                    }
                    continue;
                }
                Ok(Read::File(stamp, contents)) => {
                    tab.disk.stamp = stamp;
                    if tab.disk.pending.is_none() {
                        let changed = contents.2 != tab.hash;
                        if !manual && (!changed || tab.disk.seen.as_ref() == Some(&contents.2)) {
                            if !changed {
                                tab.disk.seen = None;
                            }
                            if was_offline {
                                self.snapshot_later();
                            }
                            unsafe {
                                InvalidateRect(self.w, null(), 0);
                            }
                            continue;
                        }
                        if tab.dirty() || !manual {
                            let why = if changed {
                                "changed on disk"
                            } else {
                                "has unsaved edits"
                            };
                            let warning = if tab.dirty() {
                                "\n\nReloading discards your unsaved edits."
                            } else {
                                ""
                            };
                            let prompt = format!(
                                "{} {why}. Reload it now?{warning}\n\nChoose No to keep the current text.",
                                tab.title()
                            );
                            if dialog(self.w, &prompt, MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2)
                                != IDYES
                            {
                                if changed {
                                    tab.disk.seen = Some(contents.2);
                                    tab.forced = true;
                                }
                                self.update_indicators();
                                self.snapshot_later();
                                unsafe {
                                    InvalidateRect(self.w, null(), 0);
                                }
                                return Ok(());
                            }
                        }
                    }
                    tab.load_disk(contents)?;
                    if i == self.index {
                        self.preview_later();
                        occurrences::schedule(self.w, true);
                    }
                    self.update_indicators();
                    self.snapshot_later();
                }
            }
            unsafe {
                InvalidateRect(self.w, null(), 0);
            }
        }
        Ok(())
    }
}
#[test]
fn disk_check_distinguishes_edits_and_missing_files() {
    let path = std::env::temp_dir().join(format!(
        "mte-watch-{}-{}.txt",
        std::process::id(),
        files::now()
    ));
    fs::write(&path, b"old").unwrap();
    let Read::File(stamp, (_, _, hash)) = read(&path, None).unwrap() else {
        panic!()
    };
    assert!(matches!(read(&path, stamp), Ok(Read::Unchanged)));
    fs::write(&path, b"new version").unwrap();
    let Read::File(_, (_, _, new)) = read(&path, stamp).unwrap() else {
        panic!()
    };
    assert_ne!(new, hash);
    assert!(files::atomic(&path, b"draft", Some(&hash), None).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"new version");
    fs::remove_file(&path).unwrap();
    assert!(read(&path, stamp).is_err());
}
