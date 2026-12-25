use super::*;

const DELIMITERS: &[u8] = b"()[]{}<>\"'";

fn quote_mate(text: &[u8], at: usize) -> Option<usize> {
    let mut open = None;
    let mut escaped = false;
    for (i, &c) in text.iter().enumerate() {
        if escaped {
            escaped = false;
            continue;
        }
        if c == b'\\' {
            escaped = true;
            continue;
        }
        if !matches!(c, b'"' | b'\'') {
            continue;
        }
        if c == b'\''
            && i > 0
            && text[i - 1].is_ascii_alphanumeric()
            && text.get(i + 1).is_some_and(u8::is_ascii_alphanumeric)
        {
            continue;
        }
        match open {
            None => open = Some((i, c)),
            Some((start, quote)) if quote == c => {
                if start == at {
                    return Some(i);
                }
                if i == at {
                    return Some(start);
                }
                open = None;
            }
            _ => {}
        }
    }
    None
}

impl Editor {
    // Scintilla positions are UTF-8 byte offsets, including on Windows.
    pub fn range(self, start: usize, end: usize) -> Vec<u8> {
        #[repr(C)]
        struct Range {
            start: isize,
            end: isize,
            data: *mut u8,
        }
        let mut buf = vec![0; end - start + 1];
        let mut range = Range {
            start: start as isize,
            end: end as isize,
            data: buf.as_mut_ptr(),
        };
        let n = self.send(SCI_GETTEXTRANGEFULL, 0, (&mut range as *mut Range) as isize);
        buf.truncate(n.max(0) as usize);
        buf
    }
    fn escaped(self, mut at: usize) -> bool {
        let mut odd = false;
        while at > 0 && self.send(SCI_GETCHARAT, at - 1, 0) == b'\\' as isize {
            odd = !odd;
            at -= 1;
        }
        odd
    }

    // Insert from the end to preserve all original selection offsets. Scintilla
    // moves the already positioned carets when earlier text is inserted.
    pub fn type_pair(self, ch: usize, path: Option<&Path>) -> bool {
        let Ok(c) = u8::try_from(ch) else {
            return false;
        };
        if !DELIMITERS.contains(&c)
            || path.is_some_and(|p| matches!(files::extension(p).as_str(), "txt" | "md"))
            || self.query(SCI_GETREADONLY) != 0
            || self.query(SCI_GETSELECTIONMODE) != 0
        {
            return false;
        }
        let close = match c {
            b'(' => Some(b')'),
            b'[' => Some(b']'),
            b'{' => Some(b'}'),
            b'<' => Some(b'>'),
            b'"' | b'\'' => Some(c),
            _ => None,
        };
        let mut edits = Vec::new();
        for i in 0..self.query(SCI_GETSELECTIONS) as usize {
            let start = self.send(SCI_GETSELECTIONNSTART, i, 0) as usize;
            let end = self.send(SCI_GETSELECTIONNEND, i, 0) as usize;
            let empty = start == end;
            let quote = close == Some(c);
            if empty && quote && self.escaped(start) {
                return false;
            }
            let step = empty
                && (quote || close.is_none())
                && self.send(SCI_GETCHARAT, start, 0) == ch as isize;
            if !step && close.is_none() {
                return false;
            }
            edits.push((start, end, i, step));
        }
        edits.sort_unstable();
        self.query(SCI_BEGINUNDOACTION);
        for (start, end, i, step) in edits.into_iter().rev() {
            if !step {
                let closer = close.unwrap() as char;
                if start == end {
                    self.replace(start, start, &format!("{}{closer}", c as char));
                } else {
                    self.replace(end, end, &closer.to_string());
                    self.replace(start, start, &(c as char).to_string());
                }
            }
            self.send(SCI_SETSELECTIONNANCHOR, i, (start + 1) as isize);
            self.send(SCI_SETSELECTIONNCARET, i, (end + 1) as isize);
        }
        self.query(SCI_ENDUNDOACTION);
        self.query(SCI_SCROLLCARET);
        true
    }

    pub fn code_styles(self, lang: &str, dark: bool, gutter: isize, dim: isize) {
        for key in [
            c"fold",
            c"fold.comment",
            c"fold.preprocessor",
            c"fold.html",
            c"fold.compact",
        ] {
            self.send(
                SCI_SETPROPERTY,
                key.as_ptr() as usize,
                c"1".as_ptr() as isize,
            );
        }
        self.send(SCI_SETMARGINTYPEN, 2, 0);
        self.send(SCI_SETMARGINMASKN, 2, 0xfe000000);
        self.send(
            SCI_SETMARGINWIDTHN,
            2,
            if matches!(lang, "Text" | "INI") {
                0
            } else {
                chrome::px(self.hwnd, 16) as isize
            },
        );
        self.send(SCI_SETMARGINSENSITIVEN, 2, 1);
        self.send(SCI_SETFOLDMARGINCOLOUR, 1, gutter);
        self.send(SCI_SETFOLDMARGINHICOLOUR, 1, gutter);
        for mark in 25..=31 {
            let symbol = match mark {
                25 | 30 => 2,
                26 | 31 => 6,
                _ => 5,
            };
            self.send(SCI_MARKERDEFINE, mark, symbol);
            self.send(SCI_MARKERSETFORE, mark, dim);
            self.send(SCI_MARKERSETBACK, mark, dim);
        }
        // Let Scintilla handle gutter clicks, revealing hidden lines and edits to headers.
        self.send(SCI_SETAUTOMATICFOLD, 7, 0);
        for (style, bg) in [
            (34, if dark { 0x5c6840 } else { 0xc3f4c6 }),
            (35, if dark { 0x414591 } else { 0xc4c4ff }),
        ] {
            self.send(SCI_STYLESETBACK, style, bg);
            self.send(SCI_STYLESETBOLD, style, 1);
        }
    }
    pub fn braces(self) -> Option<(usize, isize)> {
        if self.query(SCI_GETSELECTIONS) != 1 {
            return None;
        }
        let start = self.query(SCI_GETSELECTIONSTART) as usize;
        let end = self.query(SCI_GETSELECTIONEND) as usize;
        let is_pair = |i| DELIMITERS.contains(&(self.send(SCI_GETCHARAT, i, 0) as u8));
        let at = match end - start {
            0 => start
                .checked_sub(1)
                .filter(|&i| is_pair(i))
                .or_else(|| is_pair(start).then_some(start))?,
            1 if is_pair(start) => start,
            _ => return None,
        };
        let ch = self.send(SCI_GETCHARAT, at, 0) as u8;
        if matches!(ch, b'\'' | b'"') {
            let line = self.send(SCI_LINEFROMPOSITION, at, 0) as usize;
            // Prefer pairs on this line, then look for a multiline string.
            // Bound reads so a click in a minified file stays responsive.
            let left = at.saturating_sub(65536);
            let right = (at + 65537).min(self.query(SCI_GETLENGTH) as usize);
            let base = left.max(self.send(SCI_POSITIONFROMLINE, line, 0) as usize);
            let limit = right.min(self.send(SCI_GETLINEENDPOSITION, line, 0) as usize);
            let mate = quote_mate(&self.range(base, limit), at - base)
                .map(|i| base + i)
                .or_else(|| {
                    let first = self.send(SCI_LINEFROMPOSITION, left, 0) as usize;
                    let from = if left == 0 {
                        0
                    } else {
                        (self.send(SCI_POSITIONFROMLINE, first + 1, 0) as usize).min(base)
                    };
                    if from == base && limit == right {
                        return None;
                    }
                    quote_mate(&self.range(from, right), at - from).map(|i| from + i)
                })?;
            return Some((at, mate as isize));
        }
        Some((at, self.send(SCI_BRACEMATCH, at, 0)))
    }
    pub fn show_braces(self) -> Option<usize> {
        let pair = self.braces();
        match pair {
            None => self.send(SCI_BRACEHIGHLIGHT, usize::MAX, -1),
            Some((at, -1)) => self.send(SCI_BRACEBADLIGHT, at, 0),
            Some((at, end)) => self.send(SCI_BRACEHIGHLIGHT, at, end),
        };
        pair.and_then(|(_, mate)| usize::try_from(mate).ok())
    }
    pub fn line(self) -> usize {
        self.send(
            SCI_LINEFROMPOSITION,
            self.query(SCI_GETCURRENTPOS) as usize,
            0,
        ) as usize
    }
    pub fn go_line(self, number: usize) -> Res<()> {
        let n = self.query(SCI_GETLINECOUNT) as usize;
        if !(1..=n).contains(&number) {
            return Err(format!("Enter a line number from 1 to {n}."));
        }
        let line = number - 1;
        self.send(SCI_ENSUREVISIBLE, line, 0);
        let pos = self.send(SCI_POSITIONFROMLINE, line, 0) as usize;
        self.select(pos, pos);
        Ok(())
    }
    pub fn newline(self, lang: &str, width: usize) {
        let line = self.line();
        let mut indent = self.send(SCI_GETLINEINDENTATION, line, 0) as usize;
        let caret = self.query(SCI_GETCURRENTPOS) as usize;
        let mut pos = caret;
        let start = self.send(SCI_POSITIONFROMLINE, line, 0) as usize;
        while pos > start {
            let c = self.send(SCI_GETCHARAT, pos - 1, 0) as u8;
            if c == b' ' || c == b'\t' {
                pos -= 1;
                continue;
            }
            if (b"([{".contains(&c) && !matches!(lang, "Text" | "Markdown"))
                || (c == b':' && matches!(lang, "Python" | "YAML"))
            {
                indent += width;
            }
            break;
        }
        self.query(SCI_BEGINUNDOACTION);
        self.query(SCI_NEWLINE);
        if self.line() == line + 1 && caret > start {
            self.send(SCI_SETLINEINDENTATION, line + 1, indent as isize);
            self.send(
                SCI_GOTOPOS,
                self.send(SCI_GETLINEINDENTPOSITION, line + 1, 0) as usize,
                0,
            );
        }
        self.query(SCI_ENDUNDOACTION);
    }
}
impl App {
    pub fn go_bar(&mut self) {
        self.stop_search();
        self.mode = 5;
        self.layout();
        unsafe {
            SetWindowTextW(
                self.ui.line,
                wide(self.ed().line().saturating_add(1).to_string()).as_ptr(),
            );
            SetFocus(self.ui.line);
            SendMessageW(self.ui.line, EM_SETSEL, 0, -1);
        }
    }
}
