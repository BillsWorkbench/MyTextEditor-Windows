//! Render only this prototype's Scintilla client to an in-memory bitmap after
//! sampling the benchmark. No desktop capture or other window is involved.
use super::*;

/// Exact solid interiors of keyword, comment and number glyphs.
pub unsafe fn palette(ed: Editor) -> [usize; 3] {
    unsafe {
        let mut rect: RECT = zeroed();
        GetClientRect(ed.hwnd, &mut rect);
        if rect.right < 1 || rect.bottom < 1 {
            return [0; 3];
        }
        let mut info: BITMAPINFO = zeroed();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = rect.right;
        info.bmiHeader.biHeight = -rect.bottom;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return [0; 3];
        }
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if bitmap.is_null() {
            DeleteDC(dc);
            return [0; 3];
        }
        let previous = SelectObject(dc, bitmap);
        SendMessageW(ed.hwnd, WM_PRINTCLIENT, dc as usize, PRF_CLIENT as isize);
        GdiFlush();
        let pixels = std::slice::from_raw_parts(
            bits.cast::<u32>(),
            rect.right as usize * rect.bottom as usize,
        );
        // Opt-in test fixture export on stderr. Never write to the input path.
        if std::env::var_os("MTE_DUMP_BGRA").is_some() {
            use std::io::Write;
            let mut pipe = std::io::stderr().lock();
            let _ = pipe.write_all(&rect.right.to_le_bytes());
            let _ = pipe.write_all(&rect.bottom.to_le_bytes());
            let _ = pipe.write_all(std::slice::from_raw_parts(
                bits.cast::<u8>(),
                pixels.len() * 4,
            ));
        }
        let mut hits = [0; 3];
        for p in pixels {
            match p & 0xffffff {
                0x852499 => hits[0] += 1,
                0x236f37 => hits[1] += 1,
                0x006792 => hits[2] += 1,
                _ => {}
            }
        }
        SelectObject(dc, previous);
        DeleteObject(bitmap);
        DeleteDC(dc);
        hits
    }
}
