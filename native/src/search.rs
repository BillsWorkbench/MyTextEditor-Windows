use super::*;
use regex::{NoExpand, Regex, RegexBuilder};
use std::{
    collections::HashSet,
    os::windows::fs::MetadataExt,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
#[derive(Clone, PartialEq, Debug)]
pub struct Query {
    pub find: String,
    pub replace: String,
    pub case: bool,
    pub word: bool,
    pub regex: bool,
    pub preview_changes: bool,
}
impl Query {
    pub fn pattern(&self) -> Res<Regex> {
        if self.find.is_empty() {
            return Err("Enter text to find.".into());
        }
        let mut f = if self.regex {
            self.find.clone()
        } else {
            regex::escape(&self.find)
        };
        if self.word {
            f = format!(r"\b(?:{f})\b");
        }
        RegexBuilder::new(&f)
            .case_insensitive(!self.case)
            .multi_line(self.regex)
            .crlf(self.regex)
            .build()
            .map_err(|e| e.to_string())
    }
    fn replace_all<'a>(&self, re: &Regex, text: &'a str) -> std::borrow::Cow<'a, str> {
        if self.regex {
            re.replace_all(text, self.replace.as_str())
        } else {
            re.replace_all(text, NoExpand(&self.replace))
        }
    }

    pub fn edit(&self, ed: Editor, action: usize) -> Res<String> {
        let regex = self.pattern()?;
        if matches!(action, REPLACE | ALL) && ed.query(SCI_GETREADONLY) != 0 {
            return Err("This file is read-only.".into());
        }
        let s = ed.text()?;
        let a = ed.query(SCI_GETSELECTIONSTART) as usize;
        let b = ed.query(SCI_GETSELECTIONEND) as usize;
        if action == ALL {
            let count = regex.find_iter(&s).count();
            if count != 0 {
                let new = self.replace_all(&regex, &s);
                ed.query(SCI_BEGINUNDOACTION);
                ed.replace(0, s.len(), &new);
                ed.query(SCI_ENDUNDOACTION);
                ed.select(0, 0);
            }
            return Ok(format!("{count} replacements"));
        }
        if action == REPLACE {
            if let Some(caps) = regex
                .captures_at(&s, a)
                .filter(|c| c.get(0).unwrap().range() == (a..b))
            {
                let mut value = String::new();
                if self.regex {
                    caps.expand(&self.replace, &mut value);
                } else {
                    value.push_str(&self.replace);
                }
                ed.replace(a, b, &value);
                let pos = a + value.len();
                ed.select(pos, pos);
                return Ok("Replaced one match".into());
            }
        }
        // A zero-width match leaves the caret unchanged. Skip it on the next
        // search, advancing by a whole UTF-8 character even for non-ASCII text.
        let m = if action == PREV {
            regex
                .find_iter(&s)
                .take_while(|m| m.end() <= a && m.start() < a)
                .last()
                .or_else(|| regex.find_iter(&s).last())
        } else {
            regex
                .find_at(&s, b)
                .and_then(|m| {
                    if a == b && m.end() == b {
                        s[b..]
                            .chars()
                            .next()
                            .and_then(|ch| regex.find_at(&s, b + ch.len_utf8()))
                    } else {
                        Some(m)
                    }
                })
                .or_else(|| regex.find(&s))
        };
        if let Some(m) = m {
            ed.select(m.start(), m.end());
            Ok("".into())
        } else {
            Ok("No matches".into())
        }
    }
}
pub struct Row {
    pub path: PathBuf,
    pub pos: usize,
    pub len: usize,
    pub description: String,
}
pub struct Plan {
    pub path: PathBuf,
    pub hash: String,
    pub count: usize,
}
pub struct Results {
    pub query: Query,
    pub root: PathBuf,
    pub rows: Vec<Row>,
    pub plan: Vec<Plan>,
    pub skipped: usize,
    pub truncated: bool,
}
pub type Cancel = Arc<AtomicBool>;
pub fn folder(root: PathBuf, q: Query, open: HashSet<String>, cancel: Cancel) -> Res<Results> {
    let re = q.pattern()?;
    let mut todo = vec![root.clone()];
    let mut out = Results {
        root,
        query: q,
        rows: vec![],
        plan: vec![],
        skipped: 0,
        truncated: false,
    };
    while let Some(dir) = todo.pop() {
        let Ok(entries) = std::fs::read_dir(dir) else {
            out.skipped += 1;
            continue;
        };
        for entry in entries.flatten() {
            if cancel.load(Ordering::Relaxed) {
                return Err("Search cancelled".into());
            }
            let p = entry.path();
            let Ok(meta) = entry.metadata() else {
                out.skipped += 1;
                continue;
            };
            let name = files::name(&p);
            if name.starts_with('.')
                || meta.file_attributes() & 0x406 != 0
                || matches!(name.as_str(), "node_modules" | "target" | "bin" | "obj")
                || name.ends_with(".mte-bak")
            {
                continue;
            }
            if meta.is_dir() {
                todo.push(p);
                continue;
            }
            if !meta.is_file()
                || meta.len() > 16 * 1024 * 1024
                || matches!(
                    files::extension(&p).as_str(),
                    "exe" | "dll" | "zip" | "pdf" | "png" | "jpg" | "gif" | "ico" | "pdb"
                )
            {
                out.skipped += 1;
                continue;
            }
            let Ok(bytes) = std::fs::read(&p) else {
                out.skipped += 1;
                continue;
            };
            // Searching doesn't need a content hash. Keep it for writes only.
            let hash = if out.query.preview_changes {
                files::digest(&bytes)
            } else {
                String::new()
            };
            let Ok((text, _)) = files::decode_owned(bytes) else {
                out.skipped += 1;
                continue;
            };
            let can_write = !meta.permissions().readonly() && !open.contains(&files::key(&p));
            let mut count = 0;
            let mut at = 0;
            let mut line = 1;
            for caps in re.captures_iter(&text) {
                let m = caps.get(0).unwrap();
                if out.rows.len() == 5000 {
                    out.truncated = true;
                    return Ok(out);
                }
                count += 1;
                line += text[at..m.start()].matches('\n').count();
                at = m.start();
                let rel = p.strip_prefix(&out.root).unwrap_or(&p).display();
                let excerpt = if out.query.preview_changes {
                    let mut after = String::new();
                    if out.query.regex {
                        caps.expand(&out.query.replace, &mut after);
                    } else {
                        after.push_str(&out.query.replace);
                    }
                    let short = |s: &str| -> String {
                        if s.is_empty() {
                            return "(empty)".into();
                        }
                        let mut v: String = s.chars().take(60).collect();
                        if v.len() < s.len() {
                            v.push('\u{2026}');
                        }
                        v.replace('\r', "\\r").replace('\n', "\\n")
                    };
                    format!("{}  \u{2192}  {}", short(m.as_str()), short(&after))
                } else {
                    text[m.start()..]
                        .chars()
                        .take(95)
                        .take_while(|&c| c != '\r' && c != '\n')
                        .collect()
                };
                out.rows.push(Row {
                    path: p.clone(),
                    pos: m.start(),
                    len: m.len(),
                    description: format!(
                        "{}{}   ·   {}    {}",
                        if can_write { "" } else { "[skip] " },
                        rel,
                        line,
                        excerpt
                    ),
                });
            }
            if count > 0 && can_write {
                out.plan.push(Plan {
                    path: p,
                    hash,
                    count,
                });
            }
        }
    }
    Ok(out)
}
impl Results {
    pub fn apply(&self, open: &[PathBuf]) -> Res<String> {
        if !self.query.preview_changes {
            return Err("Preview the replacements before applying them.".into());
        }
        if self.truncated || self.plan.len() > 500 {
            return Err("Narrow the search before replacing.".into());
        }
        let re = self.query.pattern()?;
        let stamp = files::now();
        let mut changed = 0;
        let mut skipped = 0;
        for file in &self.plan {
            let p = &file.path;
            if open.iter().any(|f| files::same(f, p)) {
                skipped += 1;
                continue;
            }
            let run = || -> Res<()> {
                let (s, enc, hash) = files::read(p)?;
                if hash != file.hash {
                    return Err("Changed since preview".into());
                }
                let new = self.query.replace_all(&re, &s);
                let bak = p.with_file_name(format!("{}.{stamp}.mte-bak", files::name(p)));
                files::atomic(p, &files::encode(&new, enc)?, Some(&hash), Some(&bak))
            };
            if run().is_ok() {
                changed += 1;
            } else {
                skipped += 1;
            }
        }
        Ok(format!(
            "Updated {changed} files. Skipped {skipped} open, changed or unavailable files.\nOriginals are beside each updated file with the suffix .{stamp}.mte-bak."
        ))
    }
}
#[test]
fn folder_replace_protects_open_and_changed_files() {
    let dir = std::env::temp_dir().join(format!(
        "mte-search-{}-{}",
        std::process::id(),
        files::now()
    ));
    std::fs::create_dir(&dir).unwrap();
    for n in ["a", "b", "c"] {
        std::fs::write(dir.join(n), b"one One ones\r\n").unwrap();
    }
    let q = Query {
        find: "one".into(),
        replace: "$5".into(),
        case: false,
        word: true,
        regex: false,
        preview_changes: true,
    };
    let r = folder(
        dir.clone(),
        q,
        HashSet::from([files::key(&dir.join("a"))]),
        Cancel::default(),
    )
    .unwrap();
    assert_eq!(r.rows.len(), 6);
    assert_eq!(r.plan.len(), 2);
    std::fs::write(dir.join("b"), "changed").unwrap();
    r.apply(&[]).unwrap();
    assert_eq!(std::fs::read(dir.join("a")).unwrap(), b"one One ones\r\n");
    assert_eq!(std::fs::read(dir.join("b")).unwrap(), b"changed");
    assert_eq!(std::fs::read(dir.join("c")).unwrap(), b"$5 $5 ones\r\n");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 4);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn regex_folder_captures_and_literal_dollars() {
    let dir = std::env::temp_dir().join(format!(
        "mte-regex5-{}-{}",
        std::process::id(),
        files::now()
    ));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("list.txt");
    std::fs::write(&path, "A-21\r\nb-54\r\nC-88").unwrap();
    let q = Query {
        regex: true,
        preview_changes: true,
        case: true,
        word: false,
        find: r"^([A-Z])-(\d+)$".into(),
        replace: "$2 / $1 / $$".into(),
    };
    let r = folder(dir.clone(), q, HashSet::new(), Cancel::default()).unwrap();
    assert_eq!(r.rows.len(), 2);
    assert!(r.rows[0].description.contains("21 / A / $"));
    assert_eq!(r.plan[0].count, 2);
    r.apply(&[]).unwrap();
    assert_eq!(
        std::fs::read_to_string(path).unwrap(),
        "21 / A / $\r\nb-54\r\n88 / C / $"
    );
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
    std::fs::remove_dir_all(dir).unwrap();
}
