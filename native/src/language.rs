use super::*;
use std::ffi::CString;
pub fn language(path: &Path) -> &'static str {
    match files::extension(path).as_str() {
        "py" | "pyw" => "Python",
        "ps1" | "psm1" | "psd1" => "PowerShell",
        "c" | "h" | "cpp" | "cxx" | "hpp" => "C++",
        "cs" => "C#",
        "js" | "jsx" | "mjs" | "cjs" => "JavaScript",
        "ts" | "tsx" => "TypeScript",
        "json" | "jsonc" => "JSON",
        "sql" => "SQL",
        "rs" => "Rust",
        "html" | "htm" => "HTML",
        "xml" | "xaml" | "svg" | "csproj" => "XML",
        "php" => "PHP",
        "md" | "markdown" => "Markdown",
        "yaml" | "yml" => "YAML",
        "css" => "CSS",
        "sh" | "bash" => "Shell",
        "ini" | "cfg" | "properties" => "INI",
        "java" => "Java",
        _ => "Text",
    }
}
impl Editor {
    pub fn syntax(self, lang: &str, dark: bool) -> Res<()> {
        let (lexer, words) = match lang {
            "Python" => (
                "python",
                "False None True and as assert async await break class continue def del elif else except finally for from global if import in is lambda nonlocal not or pass raise return try while with yield match case",
            ),
            "JavaScript" | "TypeScript" => (
                "cpp",
                "as async await break case catch class const continue debugger declare default delete do else enum export extends false finally for from function if implements import in instanceof interface let new null of private protected public return static super switch this throw true try typeof undefined var void while with yield type string number boolean",
            ),
            "C++" | "C#" | "Java" => (
                "cpp",
                "abstract as async auto await bool boolean break byte case catch char class const continue decimal default delegate do double else enum event explicit extends extern false final finally fixed float for foreach friend goto if implements import in inline int interface internal is long namespace new null nullptr object operator out override package private protected public readonly ref return short signed sizeof static string struct switch template this throw throws true try typedef typename uint union unsigned using var virtual void volatile while yield",
            ),
            "Rust" => (
                "rust",
                "as async await break const continue crate dyn else enum extern false fn for if impl in let loop match mod move mut pub ref return self Self static struct super trait true type union unsafe use where while",
            ),
            "PowerShell" => (
                "powershell",
                "begin break catch class continue data define do dynamicparam else elseif end enum exit filter finally for foreach from function if in param process return switch throw trap try until using var while workflow",
            ),
            "SQL" => (
                "sql",
                "add all alter and as asc begin between by case cast column commit count create cross database default delete desc distinct drop else end exists from full function group having in index inner insert into is join left like limit not null on or order outer primary procedure right rollback select set sum table then top union update values view when where with",
            ),
            "JSON" => ("json", "false true null"),
            "YAML" => ("yaml", "false true yes no null"),
            "HTML" | "PHP" => (
                "hypertext",
                "html body head div p span img main link script style a h1 h2 h3 title ul ol li input",
            ),
            "XML" => ("xml", ""),
            "CSS" => (
                "css",
                "color display height width margin padding background font-family font-size border position",
            ),
            "Shell" => (
                "bash",
                "case do done elif else esac export fi for function if in local return then until while",
            ),
            "Markdown" => ("markdown", ""),
            "INI" => ("props", ""),
            _ => ("null", ""),
        };
        self.set_lexer(lexer)?;
        let kw = CString::new(words).unwrap();
        self.send(SCI_SETKEYWORDS, 0, kw.as_ptr() as isize);
        let [fg, bg, gutter, dim, comment, number, string, keyword, ident] = if dark {
            [
                0xf3e9dd, 0x261f1a, 0x2f2721, 0xb29e8a, 0x9bcc8a, 0xe8d78a, 0x94b6f7, 0xf59ee1,
                0xffc280,
            ]
        } else {
            [
                0x35251a, 0xffffff, 0xf9f6f3, 0x887968, 0x376f23, 0x926700, 0x2739a4, 0x992485,
                0xa25700,
            ]
        };
        self.send(SCI_STYLESETFORE, 32, fg);
        self.send(SCI_STYLESETBACK, 32, bg);
        self.send(SCI_STYLECLEARALL, 0, 0);
        self.code_styles(lang, dark, gutter, dim);
        self.send(SCI_STYLESETBACK, 33, gutter);
        self.send(SCI_STYLESETFORE, 33, dim);
        self.send(SCI_SETCARETFORE, fg as usize, 0);
        self.send(SCI_SETSELBACK, 1, if dark { 0x885732 } else { 0xffe3be });
        self.send(
            SCI_SETADDITIONALSELBACK,
            if dark { 0x865438 } else { 0xffdbab },
            0,
        );
        self.send(
            SCI_SETCARETLINEBACK,
            if dark { 0x392e26 } else { 0xfff9f3 },
            0,
        );
        let groups: [&[usize]; 5] = match lexer {
            "python" => [
                &[1, 12],
                &[2],
                &[3, 4, 6, 7, 13, 16, 17, 18, 19],
                &[5, 14],
                &[8, 9, 15],
            ],
            "json" => [&[6, 7], &[1], &[2, 5], &[11, 12], &[4, 9]],
            "powershell" => [&[1, 13, 16], &[4], &[2, 3, 14, 15], &[8, 9, 10, 11], &[5]],
            "hypertext" | "xml" => [
                &[9, 20, 124, 125],
                &[5, 122],
                &[6, 7, 119, 120],
                &[1, 2, 11, 12, 13, 121],
                &[3, 4, 10, 123],
            ],
            "markdown" => [
                &[15],
                &[13, 14],
                &[19, 20, 21],
                &[2, 3, 6, 7, 8, 9, 10, 11],
                &[18],
            ],
            "yaml" => [&[1], &[4], &[7], &[3, 6], &[2, 5]],
            "rust" => [
                &[1, 2, 3, 4],
                &[5],
                &[13, 14, 15, 20, 21],
                &[6, 7, 8],
                &[18, 19],
            ],
            "bash" => [&[2], &[3], &[5, 6], &[4], &[9, 10]],
            "props" => [&[1], &[], &[4], &[2], &[5]],
            "css" => [&[9], &[8], &[13, 14], &[1, 2, 3], &[6, 7]],
            _ => [
                &[1, 2, 3, 15],
                &[4],
                &[6, 7, 13, 14, 20],
                &[5, 16],
                &[9, 17],
            ],
        };
        for (ids, c) in groups
            .into_iter()
            .zip([comment, number, string, keyword, ident])
        {
            for &i in ids {
                self.send(SCI_STYLESETFORE, i, c);
                if c == keyword {
                    self.send(SCI_STYLESETBOLD, i, 1);
                }
            }
        }
        self.resize_margin();
        Ok(())
    }
    pub fn text(self) -> Res<String> {
        let n = self.query(SCI_GETLENGTH) as usize;
        let mut buf = vec![0u8; n + 1];
        let got = self.send(SCI_GETTEXT, n + 1, buf.as_mut_ptr() as isize);
        if got != n as isize {
            return Err("Could not read the complete editor buffer.".into());
        }
        buf.truncate(n);
        String::from_utf8(buf).map_err(|_| "Invalid UTF-8 in document".into())
    }
    pub fn select(self, start: usize, end: usize) {
        self.send(
            SCI_ENSUREVISIBLE,
            self.send(SCI_LINEFROMPOSITION, start, 0) as usize,
            0,
        );
        self.send(SCI_SETSEL, start, end as isize);
        self.query(SCI_SCROLLCARET);
    }
    pub fn replace(self, start: usize, end: usize, repl: &str) {
        self.send(SCI_SETTARGETRANGE, start, end as isize);
        self.send(SCI_REPLACETARGET, repl.len(), repl.as_ptr() as isize);
    }
    pub fn initial_text(self, text: &str) -> Res<()> {
        if text.as_bytes().contains(&0) {
            return Err("Unsupported NUL byte".into());
        }
        let eol = match text.as_bytes().iter().position(|&b| b == 10 || b == 13) {
            Some(i) if text.as_bytes()[i] == 10 => 2,
            Some(i) if text.as_bytes().get(i + 1) != Some(&10) => 1,
            _ => 0,
        };
        // On large jumps let Scintilla catch up to the viewport during idle time.
        // SC_IDLESTYLING_TOVISIBLE avoids blocking paint on all intervening lines.
        self.send(
            SCI_SETIDLESTYLING,
            usize::from(text.len() > 2 * 1024 * 1024),
            0,
        );
        self.send(SCI_SETEOLMODE, eol, 0);
        self.send(SCI_SETUNDOCOLLECTION, 0, 0);
        self.query(SCI_CLEARALL);
        self.send(SCI_APPENDTEXT, text.len(), text.as_ptr() as isize);
        self.send(SCI_SETUNDOCOLLECTION, 1, 0);
        self.query(SCI_EMPTYUNDOBUFFER);
        self.query(SCI_SETSAVEPOINT);
        self.query(SCI_GOTOPOS);
        self.resize_margin();
        if self.query(SCI_GETLENGTH) != text.len() as isize {
            return Err("Incomplete document load".into());
        }
        Ok(())
    }
}
