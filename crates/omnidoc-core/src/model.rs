// SPDX-License-Identifier: GPL-3.0-only
//! Rich document model: paragraphs made of formatted runs.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Style { #[default] Normal, Title, H1, H2, H3, Quote, Code }
impl Style {
    pub fn level(self) -> u8 { match self { Style::H1 => 1, Style::H2 => 2, Style::H3 => 3, _ => 0 } }
    pub fn from_level(l: u32) -> Style { match l { 1 => Style::H1, 2 => Style::H2, 3 => Style::H3, _ => Style::Normal } }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Align { #[default] Left, Center, Right, Justify }

/// A formatted piece of text. `size` is in points (None = style default), `color` is 0xRRGGBB (None = automatic).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Run { pub text: String, pub bold: bool, pub italic: bool, pub underline: bool, pub strike: bool, pub size: Option<u8>, pub color: Option<u32>,
    /// Hyperlink target (None = not a link).
    pub link: Option<String>,
    /// Character spacing in half points (None = normal); negative values condense.
    pub spacing: Option<i8>,
    /// 0 = normal, 1 = superscript, 2 = subscript.
    pub script: u8,
    /// Text highlight (marker) colour.
    pub highlight: Option<u32>,
    /// Font family name (None = the document's default font).
    pub font: Option<String> }
impl Run {
    pub fn fmt_eq(&self, o: &Run) -> bool { self.bold == o.bold && self.italic == o.italic && self.underline == o.underline && self.strike == o.strike && self.size == o.size && self.color == o.color && self.link == o.link && self.spacing == o.spacing && self.script == o.script && self.highlight == o.highlight && self.font == o.font }
    pub fn plain(t: &str) -> Run { Run { text: t.into(), ..Default::default() } }
}
/// An embedded picture (PNG/JPEG/GIF bytes) with its pixel size.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Image { pub data: std::sync::Arc<Vec<u8>>, pub w: u32, pub h: u32, pub alt: String }
/// A paragraph. A table row is a paragraph with `table = true` whose cells are separated by '\t'; an image paragraph has `image` set.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Para { pub style: Style, pub align: Align, pub runs: Vec<Run>, pub table: bool, pub image: Option<Image>,
    /// Line spacing in percent of the single spacing (None = style default).
    pub spacing: Option<u16>,
    /// Space above / below the paragraph in points.
    pub before: Option<u16>, pub after: Option<u16>,
    /// Start this paragraph on a new page.
    pub page_break: bool,
    /// Left indent in points, and the extra indent of the first line in points (negative = hanging indent; saved and loaded, not drawn yet).
    pub left: u16, pub first: i16 }
impl Para {
    pub fn plain(t: &str) -> Para { Para { runs: vec![Run::plain(t)], ..Default::default() } }
    pub fn text(&self) -> String { self.runs.iter().map(|r| r.text.as_str()).collect() }
    pub fn len(&self) -> usize { self.runs.iter().map(|r| r.text.chars().count()).sum() }
    pub fn is_empty(&self) -> bool { self.len() == 0 }
    /// Split a table row into its cells (cells are separated by '\t').
    pub fn cells(&self) -> Vec<Vec<Run>> {
        let mut out: Vec<Vec<Run>> = vec![vec![]];
        for r in &self.runs { for (i, part) in r.text.split('\t').enumerate() { if i > 0 { out.push(vec![]); } if !part.is_empty() { out.last_mut().unwrap().push(Run { text: part.into(), ..r.clone() }); } } }
        out
    }
    /// Merge neighbouring runs with equal formatting and drop empty ones.
    pub fn normalize(&mut self) {
        let mut out: Vec<Run> = Vec::new();
        for r in self.runs.drain(..) {
            if r.text.is_empty() { continue; }
            match out.last_mut() { Some(l) if l.fmt_eq(&r) => l.text.push_str(&r.text), _ => out.push(r) }
        }
        self.runs = out;
    }
    /// Split the runs at a character offset.
    pub fn split(&self, off: usize) -> (Vec<Run>, Vec<Run>) {
        let (mut a, mut b, mut n) = (vec![], vec![], 0);
        for r in &self.runs {
            let l = r.text.chars().count();
            if n + l <= off { a.push(r.clone()) } else if n >= off { b.push(r.clone()) } else {
                let at = r.text.char_indices().nth(off - n).map(|x| x.0).unwrap_or(r.text.len());
                a.push(Run { text: r.text[..at].into(), ..r.clone() });
                b.push(Run { text: r.text[at..].into(), ..r.clone() });
            }
            n += l;
        }
        (a, b)
    }
}
/// Page geometry in millimetres (portrait width/height, margin on all sides).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Page { pub w_mm: u16, pub h_mm: u16, pub margin_mm: u16 }
impl Default for Page { fn default() -> Self { Page::A4 } }
impl Page {
    pub const A4: Page = Page { w_mm: 210, h_mm: 297, margin_mm: 25 };
    pub const A5: Page = Page { w_mm: 148, h_mm: 210, margin_mm: 20 };
    pub const B5: Page = Page { w_mm: 176, h_mm: 250, margin_mm: 20 };
    pub const LETTER: Page = Page { w_mm: 216, h_mm: 279, margin_mm: 25 };
    pub const LEGAL: Page = Page { w_mm: 216, h_mm: 356, margin_mm: 25 };
    /// Same paper turned by 90 degrees.
    pub fn landscape(self) -> Page { Page { w_mm: self.w_mm.max(self.h_mm), h_mm: self.w_mm.min(self.h_mm), ..self } }
    pub fn portrait(self) -> Page { Page { w_mm: self.w_mm.min(self.h_mm), h_mm: self.w_mm.max(self.h_mm), ..self } }
    pub fn is_landscape(&self) -> bool { self.w_mm > self.h_mm }
}
/// A document. `header`/`footer` are single lines; `{page}` is replaced by the page number and `{pages}` by the number of pages.
#[derive(Clone, PartialEq, Debug)]
pub struct Doc { pub paras: Vec<Para>, pub header: String, pub footer: String, pub page: Page, pub props: Props }
/// Document properties (File > Properties).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Props { pub title: String, pub author: String, pub subject: String, pub keywords: String }
impl Default for Doc { fn default() -> Self { Doc { paras: vec![Para::default()], header: String::new(), footer: String::new(), page: Page::A4, props: Props::default() } } }
impl Doc {
    pub fn from_plain(s: &str) -> Doc {
        let mut p: Vec<Para> = s.replace("\r\n", "\n").split('\n').map(Para::plain).collect();
        if p.len() > 1 && p.last().map_or(false, |x| x.is_empty()) { p.pop(); }
        Doc { paras: p, ..Default::default() }
    }
    pub fn plain(&self) -> String { self.paras.iter().map(|p| p.text() + "\n").collect() }
    pub fn words(&self) -> usize { self.paras.iter().map(|p| p.text().split_whitespace().count()).sum() }
}

/// Pieces of a header / footer line: text, the page number field, the page count field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HfPart<'a> { Text(&'a str), Page, Pages }
/// Split `{page}` and `{pages}` out of a header or footer line.
pub fn hf_parts(t: &str) -> Vec<HfPart<'_>> {
    let mut v = vec![]; let mut rest = t;
    while let Some(i) = rest.find('{') { let tail = &rest[i..];
        let (tok, part) = if tail.starts_with("{pages}") { (7, HfPart::Pages) } else if tail.starts_with("{page}") { (6, HfPart::Page) } else { v.push(HfPart::Text(&rest[..i + 1])); rest = &rest[i + 1..]; continue };
        if i > 0 { v.push(HfPart::Text(&rest[..i])); } v.push(part); rest = &rest[i + tok..]; }
    if !rest.is_empty() { v.push(HfPart::Text(rest)); } v
}
