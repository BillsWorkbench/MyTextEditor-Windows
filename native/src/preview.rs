//! Render text and styles only. Never run scripts or request external resources.
use super::*;
use tl::{Node, NodeHandle, Parser};
#[derive(Default)]
struct Page {
    text: String,
    runs: Vec<(usize, isize)>,
}
impl Page {
    fn write(&mut self, s: &str, style: isize) {
        if !s.is_empty() {
            self.text.push_str(s);
            self.runs.push((s.len(), style));
        }
    }
    fn br(&mut self) {
        if !self.text.is_empty() && !self.text.ends_with('\n') {
            self.write("\n", 0);
        }
    }
    fn visit(
        &mut self,
        parser: &Parser,
        handle: NodeHandle,
        style: isize,
        depth: usize,
        pre: bool,
    ) {
        if depth > 80 {
            return;
        }
        match handle.get(parser) {
            Some(Node::Raw(raw)) => {
                let s = raw.as_utf8_str();
                let s = html_escape::decode_html_entities(&s);
                if pre {
                    self.write(&s, style);
                    return;
                }
                for part in s.split_inclusive(char::is_whitespace) {
                    let word = part.trim_end();
                    self.write(word, style);
                    if part != word && !self.text.is_empty() && !self.text.ends_with(['\n', ' ']) {
                        self.write(" ", style);
                    }
                }
            }
            Some(Node::Tag(el)) => {
                let tag = el.name().as_utf8_str().to_lowercase();
                let tag = tag.as_str();
                if matches!(
                    tag,
                    "script"
                        | "style"
                        | "head"
                        | "template"
                        | "iframe"
                        | "object"
                        | "noscript"
                        | "svg"
                ) {
                    return;
                }
                let block = matches!(
                    tag,
                    "p" | "h1"
                        | "h2"
                        | "h3"
                        | "h4"
                        | "h5"
                        | "h6"
                        | "div"
                        | "li"
                        | "br"
                        | "pre"
                        | "tr"
                        | "blockquote"
                        | "section"
                        | "article"
                        | "hr"
                );
                if block {
                    self.br();
                }
                if tag == "li" {
                    self.write("  •  ", 5);
                }
                if tag == "blockquote" {
                    self.write("  │  ", 5);
                }
                if tag == "hr" {
                    self.write("────────────────────", 5);
                }
                if tag == "img" {
                    if let Some(Some(alt)) = el.attributes().get("alt") {
                        self.write(&format!("[{}]", alt.as_utf8_str()), 4);
                    }
                }
                let st = match tag {
                    "h1" => 1,
                    "h2" => 2,
                    "h3" | "h4" | "h5" | "h6" | "b" | "strong" | "th" => 3,
                    "em" | "i" | "blockquote" => 4,
                    "a" => 5,
                    "code" | "pre" => 6,
                    _ => style,
                };
                for child in el.children().top().iter() {
                    self.visit(parser, *child, st, depth + 1, pre || tag == "pre");
                }
                if matches!(tag, "td" | "th") {
                    self.write("    ", 0);
                }
                if block {
                    self.br();
                }
                if matches!(tag, "p" | "h1" | "h2" | "pre" | "blockquote") {
                    self.write("\n", 0);
                }
            }
            _ => {}
        }
    }
}
fn render(src: &str, html: bool) -> Res<Page> {
    let mut buffer = String::new();
    let input = if html {
        src
    } else {
        let parser = pulldown_cmark::Parser::new_ext(
            src,
            pulldown_cmark::Options::ENABLE_TABLES | pulldown_cmark::Options::ENABLE_STRIKETHROUGH,
        );
        pulldown_cmark::html::push_html(&mut buffer, parser);
        &buffer
    };
    let dom = tl::parse(input, tl::ParserOptions::default()).map_err(|e| e.to_string())?;
    let mut page = Page::default();
    for &node in dom.children() {
        page.visit(dom.parser(), node, 0, 0, false);
    }
    Ok(page)
}
pub fn refresh(to: Editor, from: Editor, html: bool) -> Res<()> {
    let mut page = if from.query(SCI_GETLENGTH) > 2 * 1024 * 1024 {
        Page {
            text: "Preview is limited to 2 MiB.".into(),
            runs: vec![],
        }
    } else {
        render(&from.text()?, html)?
    };
    let line = to.query(SCI_GETFIRSTVISIBLELINE);
    to.send(SCI_SETREADONLY, 0, 0);
    page.text = page.text.replace('\0', " ");
    let res = to.initial_text(&page.text);
    to.send(SCI_SETMARGINWIDTHN, 0, 0);
    to.query(SCI_STARTSTYLING);
    for (len, st) in page.runs {
        to.send(SCI_SETSTYLING, len, st);
    }
    to.send(SCI_SETFIRSTVISIBLELINE, line.max(0) as usize, 0);
    to.send(SCI_SETREADONLY, 1, 0);
    res
}
pub fn setup(ed: Editor, dark: bool) {
    ed.send(SCI_STYLESETFONT, 32, c"Segoe UI".as_ptr() as isize);
    ed.send(SCI_STYLESETSIZE, 32, 11);
    ed.send(SCI_STYLESETFORE, 32, if dark { 0xf3eadf } else { 0x392b21 });
    ed.send(SCI_STYLESETBACK, 32, if dark { 0x302821 } else { 0xfffcf9 });
    ed.query(SCI_STYLECLEARALL);
    for (i, size) in [(1, 21), (2, 16), (3, 12)] {
        ed.send(SCI_STYLESETSIZE, i, size);
        ed.send(SCI_STYLESETBOLD, i, 1);
    }
    ed.send(SCI_STYLESETITALIC, 4, 1);
    ed.send(SCI_STYLESETFORE, 5, if dark { 0xfbd67c } else { 0xab6610 });
    ed.send(SCI_STYLESETFONT, 6, c"Consolas".as_ptr() as isize);
    ed.send(SCI_STYLESETBACK, 6, if dark { 0x453931 } else { 0xf2ece4 });
    ed.send(SCI_SETMARGINLEFT, 0, 18);
    ed.send(SCI_SETMARGINRIGHT, 0, 16);
    ed.send(SCI_SETWRAPMODE, 1, 0);
    ed.send(SCI_SETHSCROLLBAR, 0, 0);
    ed.send(SCI_SETEXTRAASCENT, 3, 0);
    ed.send(SCI_SETEXTRADESCENT, 2, 0);
}
#[test]
fn formatted_preview() {
    let md = render("# Chapter\n\n**Bold** & sample", false).unwrap();
    assert!(md.text.contains("Chapter") && md.text.contains("Bold & sample"));
    assert!(md.runs.contains(&(7, 1)));
    let html = render("<h2>Hello &amp; goodbye</h2><script>bad()</script>", true).unwrap();
    assert!(html.text.contains("Hello & goodbye") && !html.text.contains("bad"));
}
