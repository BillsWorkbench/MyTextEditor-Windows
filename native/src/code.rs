use super::*;

impl Editor {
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
        if self.query(SCI_GETSELECTIONEMPTY) == 0 {
            return None;
        }
        let pos = self.query(SCI_GETCURRENTPOS) as usize;
        let at = [pos.checked_sub(1), Some(pos)]
            .into_iter()
            .flatten()
            .find(|&i| b"(){}[]".contains(&(self.send(SCI_GETCHARAT, i, 0) as u8)))?;
        Some((at, self.send(SCI_BRACEMATCH, at, 0)))
    }
    pub fn show_braces(self) {
        match self.braces() {
            None => self.send(SCI_BRACEHIGHLIGHT, usize::MAX, -1),
            Some((at, -1)) => self.send(SCI_BRACEBADLIGHT, at, 0),
            Some((at, end)) => self.send(SCI_BRACEHIGHLIGHT, at, end),
        };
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
