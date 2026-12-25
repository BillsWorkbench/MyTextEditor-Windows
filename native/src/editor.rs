use super::wide;
use crate::messages::*;
use std::sync::OnceLock;
use std::{
    ffi::{CString, c_void},
    ptr::null_mut,
};
use windows_sys::Win32::{Foundation::HWND, System::LibraryLoader::*, UI::WindowsAndMessaging::*};

// Both DLLs stay loaded for the life of the process, including all lexer destructors.
type CreateLexer = unsafe extern "system" fn(*const u8) -> *mut c_void;
fn load_libraries() -> Result<CreateLexer, String> {
    let runtime = crate::bundle::prepare()?;
    let dir = &runtime.dir;
    let mut lex = null_mut();
    for name in ["Scintilla.dll", "Lexilla.dll"] {
        let path = dir.join(name);
        lex = unsafe {
            LoadLibraryExW(
                wide(&path).as_ptr(),
                null_mut(),
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        };
        if lex.is_null() {
            let error = std::io::Error::last_os_error();
            return Err(format!(
                "Could not load {name}.\n{}\n\n{error}",
                path.display()
            ));
        }
    }
    let addr = unsafe { GetProcAddress(lex, c"CreateLexer".as_ptr().cast()) }
        .ok_or("Missing Lexilla export")?;
    Ok(unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, CreateLexer>(addr) })
}

#[derive(Clone, Copy)]
pub struct Editor {
    pub hwnd: HWND,
    create_lexer: CreateLexer,
}
impl Editor {
    pub unsafe fn new(parent: HWND) -> Result<Self, String> {
        static LIBRARIES: OnceLock<Result<CreateLexer, String>> = OnceLock::new();
        let create_lexer = *LIBRARIES
            .get_or_init(load_libraries)
            .as_ref()
            .map_err(Clone::clone)?;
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
        ed.send(SCI_SETLAYOUTCACHE, 2, 0); // Reuse just the visible page while scrolling.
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
    pub fn set_lexer(self, name: &str) -> Result<(), String> {
        let name = CString::new(name).map_err(|e| e.to_string())?;
        let lex = unsafe { (self.create_lexer)(name.as_ptr().cast()) };
        if lex.is_null() {
            return Err("Lexer not available".into());
        }
        self.send(SCI_SETILEXER, 0, lex as isize);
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
            ed.syntax("Python", false).unwrap();
            ed.initial_text(text).unwrap();
            ed.send(SCI_GOTOPOS, 5, 0);
            ed.select_matches();
            assert_eq!(ed.query(SCI_GETSELECTIONS), 3);
            ed.send(SCI_SETSEL, 4, 9);
            ed.select_matches();
            assert_eq!(ed.query(SCI_GETSELECTIONS), 3);
            ed.initial_text("plain").unwrap();
            assert_eq!(ed.query(SCI_GETSELECTIONS), 1);
            assert_eq!(ed.query(SCI_GETLENGTH), 5);
            assert_eq!(ed.query(SCI_GETMODIFY), 0);
            DestroyWindow(parent);
        }
    }
}
