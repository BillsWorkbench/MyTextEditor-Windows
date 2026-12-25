use super::wide;
use crate::messages::*;
use std::{
    ffi::{CString, c_void},
    path::Path,
    ptr::null_mut,
};
use windows_sys::Win32::{Foundation::HWND, System::LibraryLoader::*, UI::WindowsAndMessaging::*};

// Both DLLs stay loaded for the life of the process, including all lexer destructors.
type CreateLexer = unsafe extern "system" fn(*const u8) -> *mut c_void;
#[derive(Clone, Copy)]
pub struct Editor {
    pub hwnd: HWND,
    create_lexer: CreateLexer,
}
pub struct Document {
    pub text: CString,
    pub python: bool,
    pub eol: usize,
}

impl Document {
    pub fn read(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        Self::parse(
            bytes,
            path.extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("py") || x.eq_ignore_ascii_case("pyw")),
        )
    }
    fn parse(mut bytes: Vec<u8>, python: bool) -> Result<Self, String> {
        if bytes.starts_with(&[0xef, 0xbb, 0xbf]) {
            bytes.drain(..3);
        }
        std::str::from_utf8(&bytes).map_err(|_| "This prototype opens UTF-8 text only.")?;
        let eol = match bytes.iter().position(|&b| b == 10 || b == 13) {
            Some(i) if bytes[i] == 10 => 2,
            Some(i) if bytes.get(i + 1) != Some(&10) => 1,
            _ => 0,
        };
        Ok(Self {
            text: CString::new(bytes).map_err(|_| "Binary data or embedded NUL")?,
            python,
            eol,
        })
    }
}

impl Editor {
    pub unsafe fn new(parent: HWND) -> Result<Self, String> {
        #[cfg(test)]
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/release");
        #[cfg(not(test))]
        let dir = std::env::current_exe()
            .map_err(|e| e.to_string())?
            .parent()
            .unwrap()
            .to_owned();
        let mut lex = null_mut();
        for name in ["Scintilla.dll", "Lexilla.dll"] {
            lex = unsafe {
                LoadLibraryExW(
                    wide(dir.join(name).as_os_str()).as_ptr(),
                    null_mut(),
                    LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
                )
            };
            if lex.is_null() {
                return Err(format!("Could not load {name}. Run dependencies.ps1."));
            }
        }
        let addr = unsafe { GetProcAddress(lex, c"CreateLexer".as_ptr().cast()) }
            .ok_or("Missing Lexilla export")?;
        let create_lexer = unsafe {
            std::mem::transmute::<unsafe extern "system" fn() -> isize, CreateLexer>(addr)
        };
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                wide("Scintilla").as_ptr(),
                null_mut(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_CLIPSIBLINGS,
                0,
                0,
                1,
                1,
                parent,
                null_mut(),
                GetModuleHandleW(null_mut()),
                null_mut(),
            )
        };
        if hwnd.is_null() {
            return Err("Scintilla window creation failed".into());
        }
        let ed = Self { hwnd, create_lexer };
        ed.send(SCI_SETCODEPAGE, 65001, 0);
        ed.send(SCI_STYLESETFONT, 32, c"Consolas".as_ptr() as isize);
        ed.send(SCI_STYLESETSIZE, 32, 12);
        ed.send(SCI_STYLESETFORE, 32, 0x35251a);
        ed.send(SCI_STYLECLEARALL, 0, 0);
        ed.send(SCI_STYLESETBACK, 33, 0xf9f6f3);
        ed.send(SCI_STYLESETFORE, 33, 0x887968);
        ed.send(SCI_SETMARGINTYPEN, 0, 1);
        ed.send(SCI_SETMARGINWIDTHN, 1, 0);
        ed.send(
            SCI_SETMARGINLEFT,
            0,
            ed.send(SCI_TEXTWIDTH, 32, c" ".as_ptr() as isize),
        );
        ed.send(SCI_SETSELBACK, 1, 0xffe3be);
        ed.send(SCI_SETADDITIONALSELBACK, 0xffdbab, 0);
        crate::occurrences::configure(ed);
        ed.send(SCI_SETMULTIPLESELECTION, 1, 0);
        ed.send(SCI_SETADDITIONALSELECTIONTYPING, 1, 0);
        ed.send(SCI_SETMULTIPASTE, 1, 0);
        ed.send(SCI_SETVIRTUALSPACEOPTIONS, 1, 0);
        ed.send(SCI_SETTABWIDTH, 4, 0);
        ed.send(SCI_SETUSETABS, 0, 0);
        // Style the viewport during paint. Never force a full-document colourise.
        ed.send(SCI_SETIDLESTYLING, 0, 0);
        // Scintilla style numbers from Lexilla's SciLexer.h. Colors are COLORREF (BGR).
        for (styles, color) in [
            (&[1usize, 12][..], 0x376f23),
            (&[2], 0x926700),
            (&[3, 4, 6, 7, 13, 16, 17, 18, 19], 0x2739a4),
            (&[5, 14], 0x992485),
            (&[8, 9, 15], 0xa25700),
        ] {
            for &style in styles {
                ed.send(SCI_STYLESETFORE, style, color);
            }
        }
        ed.send(SCI_STYLESETBOLD, 5, 1);
        ed.resize_margin();
        Ok(ed)
    }
    pub(crate) fn send(self, msg: u32, w: usize, l: isize) -> isize {
        unsafe { SendMessageW(self.hwnd, msg, w, l) }
    }
    pub fn query(self, msg: u32) -> isize {
        self.send(msg, 0, 0)
    }
    pub fn resize_margin(self) {
        let digits = self.query(SCI_GETLINECOUNT).to_string().len().max(4);
        let width = self.send(SCI_TEXTWIDTH, 33, c"9".as_ptr() as isize) * (digits + 2) as isize;
        if self.query(SCI_GETMARGINWIDTHN) != width {
            self.send(SCI_SETMARGINWIDTHN, 0, width);
        }
    }
    pub fn load(self, doc: &Document) -> Result<(), String> {
        let name = if doc.python { c"python" } else { c"null" };
        let lex = unsafe { (self.create_lexer)(name.as_ptr().cast()) };
        if lex.is_null() {
            return Err("Lexilla could not create the lexer".into());
        }
        // Scintilla assumes ownership. Strings are copied synchronously.
        self.send(SCI_SETILEXER, 0, lex as isize);
        if doc.python {
            self.send(SCI_SETKEYWORDS,0,c"False None True and as assert async await break class continue def del elif else except finally for from global if import in is lambda nonlocal not or pass raise return try while with yield match case".as_ptr() as isize);
        }
        self.send(SCI_SETEOLMODE, doc.eol, 0);
        self.send(SCI_SETUNDOCOLLECTION, 0, 0);
        self.send(SCI_SETTEXT, 0, doc.text.as_ptr() as isize);
        self.send(SCI_SETUNDOCOLLECTION, 1, 0);
        self.send(SCI_EMPTYUNDOBUFFER, 0, 0);
        self.send(SCI_SETSAVEPOINT, 0, 0);
        self.send(SCI_GOTOPOS, 0, 0);
        self.resize_margin();
        if self.query(SCI_GETLENGTH) as usize != doc.text.as_bytes().len() {
            return Err("Incomplete document load".into());
        }
        Ok(())
    }
    pub fn select_matches(self) {
        let pos = self.query(SCI_GETCURRENTPOS) as usize;
        if self.query(SCI_GETSELECTIONEMPTY) != 0 {
            let start = self.send(SCI_WORDSTARTPOSITION, pos, 1);
            let end = self.send(SCI_WORDENDPOSITION, pos, 1);
            if start == end {
                return;
            }
            self.send(SCI_SETSEL, start as usize, end);
        }
        let flags = self.query(SCI_GETSEARCHFLAGS);
        self.send(SCI_SETSEARCHFLAGS, 6, 0);
        self.send(SCI_SETTARGETRANGE, 0, self.query(SCI_GETLENGTH));
        self.send(SCI_MULTIPLESELECTADDEACH, 0, 0);
        self.send(SCI_SETSEARCHFLAGS, flags as usize, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserves_utf8() {
        let d = Document::parse("\u{feff}café🐍\r\n".as_bytes().to_vec(), true).unwrap();
        assert_eq!(d.text.to_bytes(), "café🐍\r\n".as_bytes());
        assert_eq!(d.eol, 0);
    }
    #[test]
    fn refuses_binary() {
        for b in [vec![65, 0, 66], vec![255]] {
            assert!(Document::parse(b, true).is_err())
        }
    }
    #[test]
    fn endings() {
        for (s, n) in [("a\nb", 2), ("a\rb", 1), ("", 0)] {
            assert_eq!(Document::parse(s.into(), false).unwrap().eol, n)
        }
    }

    // Exercise the same match handler the Win32 keyboard loop dispatches.
    // No system input or desktop window is necessary.
    #[test]
    fn native_matches_and_document_switch() {
        unsafe {
            let parent = CreateWindowExW(
                0,
                wide("STATIC").as_ptr(),
                null_mut(),
                WS_POPUP,
                0,
                0,
                600,
                400,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null_mut()),
                null_mut(),
            );
            assert!(!parent.is_null());
            let ed = Editor::new(parent).unwrap();
            let text = "def alpha():\n    alpha() # Alpha alphabet\n    alpha()\n";
            let doc = Document::parse(text.into(), true).unwrap();
            ed.load(&doc).unwrap();
            ed.send(SCI_GOTOPOS, 5, 0);
            ed.select_matches();
            assert_eq!(ed.query(SCI_GETSELECTIONS), 3);
            ed.send(SCI_SETSEL, 4, 9);
            ed.select_matches();
            assert_eq!(ed.query(SCI_GETSELECTIONS), 3);
            ed.load(&Document::parse(b"plain".to_vec(), false).unwrap())
                .unwrap();
            assert_eq!(ed.query(SCI_GETSELECTIONS), 1);
            assert_eq!(ed.query(SCI_GETLENGTH), 5);
            assert_eq!(ed.query(SCI_GETMODIFY), 0);
            DestroyWindow(parent);
        }
    }
}
