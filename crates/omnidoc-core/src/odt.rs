// SPDX-License-Identifier: GPL-3.0-only
//! OpenDocument Text (build 202650a): `.odt`, `.ott` (template) and `.fodt` (flat XML) reader and writer.
//!
//! Written and read: text with bold, italic, underline, strike-through, size, colour, highlight, super/subscript, font family, character spacing,
//! hyperlinks, tabs, line breaks, paragraph alignment, space before/after, line spacing, left and first-line indent, page break before, headings 1-3,
//! title, quotation and preformatted paragraphs, lists (bullets and numbers become text prefixes), tables (as tab separated rows), pictures,
//! header and footer (with the page number field), page size and margins, title / subject / author / keywords.
//! Not covered: nested tables, footnotes, text frames, tracked changes, styles beyond the ones above (their direct formatting is kept).
use crate::model::*;
use crate::xml::{self, attr, esc, Ev};
use crate::zipio;
use std::collections::HashMap;

const NS: &str = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" \
xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" \
xmlns:xlink=\"http://www.w3.org/1999/xlink\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:meta=\"urn:oasis:names:tc:opendocument:xmlns:meta:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\"";
const MIME_ODT: &str = "application/vnd.oasis.opendocument.text";
const MIME_OTT: &str = "application/vnd.oasis.opendocument.text-template";

// ---------- base64 (flat ODT stores pictures inline) ----------
const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
fn b64_encode(d: &[u8]) -> String {
    let mut o = String::with_capacity(d.len() * 4 / 3 + 4);
    for c in d.chunks(3) { let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 { if i <= c.len() { o.push(B64[(n >> (18 - 6 * i) & 63) as usize] as char); } else { o.push('='); } } }
    o
}
fn b64_decode(s: &str) -> Vec<u8> {
    let (mut o, mut acc, mut bits) = (vec![], 0u32, 0u32);
    for ch in s.bytes() { let v = match ch { b'A'..=b'Z' => ch - b'A', b'a'..=b'z' => ch - b'a' + 26, b'0'..=b'9' => ch - b'0' + 52, b'+' => 62, b'/' => 63, _ => continue }; acc = acc << 6 | v as u32; bits += 6; if bits >= 8 { bits -= 8; o.push((acc >> bits) as u8); acc &= (1 << bits) - 1; } }
    o
}

// ---------- units ----------
/// "12pt", "0.5cm", "10mm", "0.2in", "1pc", "16px" -> points.
fn len_pt(s: &str) -> Option<f32> {
    let s = s.trim(); let end = s.find(|c: char| c.is_ascii_alphabetic() || c == '%').unwrap_or(s.len()); let n: f32 = s[..end].parse().ok()?;
    Some(match &s[end..] { "pt" | "" => n, "cm" => n * 28.3465, "mm" => n * 2.83465, "in" => n * 72., "pc" => n * 12., "px" => n * 0.75, _ => return None })
}
fn hex_col(s: &str) -> Option<u32> { s.strip_prefix('#').and_then(|h| if h.len() == 6 { u32::from_str_radix(h, 16).ok() } else { None }) }

// ---------- reading ----------
#[derive(Default, Clone)]
struct TP { bold: Option<bool>, italic: Option<bool>, underline: Option<bool>, strike: Option<bool>, size: Option<u8>, color: Option<u32>, highlight: Option<Option<u32>>, script: Option<u8>, font: Option<String>, spacing: Option<i8> }
#[derive(Default, Clone)]
struct PP { align: Option<Align>, before: Option<u16>, after: Option<u16>, spacing: Option<u16>, page_break: Option<bool>, left: Option<u16>, first: Option<i16> }
#[derive(Default, Clone)]
struct SD { parent: Option<String>, tp: TP, pp: PP }

fn tp_from(a: &[(String, String)]) -> TP {
    let g = |k: &str| attr(a, k);
    let script = g("text-position").and_then(|v| { let w = v.split_whitespace().next().unwrap_or(""); if w == "super" || w.trim_end_matches('%').parse::<f32>().map_or(false, |x| x > 0.) { Some(1) } else if w == "sub" || w.trim_end_matches('%').parse::<f32>().map_or(false, |x| x < 0.) { Some(2) } else { Some(0) } });
    TP { bold: g("font-weight").map(|v| v == "bold" || v.parse::<u32>().map_or(false, |n| n >= 600)), italic: g("font-style").map(|v| v == "italic" || v == "oblique"),
        underline: g("text-underline-style").map(|v| v != "none"), strike: g("text-line-through-style").map(|v| v != "none"),
        size: g("font-size").and_then(|v| if v.ends_with('%') { None } else { len_pt(v) }).map(|p| p.round().clamp(1., 255.) as u8), color: g("color").and_then(hex_col),
        highlight: g("background-color").map(|v| if v == "transparent" { None } else { hex_col(v) }), script, font: g("font-family").or_else(|| g("font-name")).map(|v| v.trim_matches('\'').trim_matches('"').to_string()).filter(|v| !v.is_empty()),
        spacing: g("letter-spacing").and_then(|v| if v == "normal" { Some(0.) } else { len_pt(v) }).map(|p| (p * 2.).round().clamp(-10., 40.) as i8) }
}
fn pp_from(a: &[(String, String)]) -> PP {
    let g = |k: &str| attr(a, k); let pt = |k: &str| g(k).and_then(len_pt);
    PP { align: g("text-align").map(|t| match t { "center" => Align::Center, "end" | "right" => Align::Right, "justify" => Align::Justify, _ => Align::Left }),
        before: pt("margin-top").map(|v| v.round().clamp(0., 600.) as u16), after: pt("margin-bottom").map(|v| v.round().clamp(0., 600.) as u16),
        spacing: g("line-height").and_then(|v| v.strip_suffix('%')).and_then(|v| v.parse::<f32>().ok()).map(|v| v.round().clamp(50., 500.) as u16),
        page_break: g("break-before").map(|v| v == "page"), left: pt("margin-left").map(|v| v.round().clamp(0., 1000.) as u16), first: pt("text-indent").map(|v| v.round().clamp(-1000., 1000.) as i16) }
}
fn is_builtin(n: &str) -> bool { n.is_empty() || n.starts_with("Heading") || matches!(n, "Standard" | "Title" | "Subtitle" | "Quotations" | "Preformatted_20_Text" | "Text_20_body" | "Text_20_Body" | "Header" | "Footer" | "Table_20_Contents" | "List_20_Paragraph" | "Default_20_Paragraph_20_Style" | "Internet_20_link" | "Source_20_Text") }
fn merge_tp(base: &mut TP, o: &TP) { macro_rules! m { ($($f:ident),*) => { $( if o.$f.is_some() { base.$f = o.$f.clone(); } )* } } m!(bold, italic, underline, strike, size, color, highlight, script, font, spacing); }
fn merge_pp(base: &mut PP, o: &PP) { macro_rules! m { ($($f:ident),*) => { $( if o.$f.is_some() { base.$f = o.$f.clone(); } )* } } m!(align, before, after, spacing, page_break, left, first); }
/// Own properties plus those of the parents, stopping at the built-in styles (those are mapped to our `Style`, not copied into every paragraph).
fn resolve(map: &HashMap<String, SD>, name: &str) -> (TP, PP) {
    let mut chain = vec![]; let mut cur = Some(name.to_string());
    while let Some(n) = cur { if chain.len() > 10 || is_builtin(&n) { break; } match map.get(&n) { Some(sd) => { chain.push(sd); cur = sd.parent.clone(); } None => break } }
    let (mut tp, mut pp) = (TP::default(), PP::default()); for sd in chain.iter().rev() { merge_tp(&mut tp, &sd.tp); merge_pp(&mut pp, &sd.pp); } (tp, pp)
}
/// The built-in style a paragraph style derives from (Title, Heading 1-3, Quotations, Preformatted Text) or Normal.
fn builtin_style(map: &HashMap<String, SD>, name: &str) -> Style {
    let mut cur = Some(name.to_string()); let mut n = 0;
    while let Some(c) = cur { n += 1; if n > 12 { break; }
        match c.as_str() { "Title" => return Style::Title, "Heading_20_1" | "Heading_20_1_20_Heading" => return Style::H1, "Heading_20_2" => return Style::H2, "Heading_20_3" => return Style::H3, "Quotations" => return Style::Quote, "Preformatted_20_Text" | "Source_20_Text" => return Style::Code, _ => {} }
        cur = map.get(&c).and_then(|s| s.parent.clone()); }
    Style::Normal
}
fn run_of(text: String, tp: &TP, link: &Option<String>) -> Run {
    let mut tp = tp.clone(); if link.is_some() { if tp.color == Some(0x0563C1) { tp.color = None; } tp.underline = None; } // the usual link look is implied by the link itself
    let tp = &tp; Run { text, bold: tp.bold.unwrap_or(false), italic: tp.italic.unwrap_or(false), underline: tp.underline.unwrap_or(false), strike: tp.strike.unwrap_or(false), size: tp.size, color: tp.color, highlight: tp.highlight.flatten(),
        script: tp.script.unwrap_or(0), font: tp.font.clone(), spacing: tp.spacing.filter(|s| *s != 0), link: link.clone(), ..Default::default() }
}

fn read_events(evs: Vec<Ev>, zip: Option<&[u8]>) -> Doc {
    // pass 1: styles, list styles, page layouts, master page
    let mut map: HashMap<String, SD> = HashMap::new(); let (mut cur, mut in_default) = (None::<String>, false);
    let mut numbered: HashMap<String, bool> = HashMap::new(); let mut cur_ls: Option<String> = None;
    let (mut layouts, mut cur_layout): (HashMap<String, Page>, Option<String>) = (HashMap::new(), None); let mut master_layout: Option<String> = None;
    for ev in &evs { match ev {
        Ev::Start(n, a) => match n.as_str() {
            "style" => { let name = attr(a, "name").unwrap_or("").to_string(); in_default = false; map.entry(name.clone()).or_default().parent = attr(a, "parent-style-name").map(String::from); cur = Some(name); }
            "default-style" => { in_default = true; cur = None; }
            "text-properties" => if let (Some(c), false) = (&cur, in_default) { if let Some(sd) = map.get_mut(c) { sd.tp = tp_from(a); } },
            "paragraph-properties" => if let (Some(c), false) = (&cur, in_default) { if let Some(sd) = map.get_mut(c) { sd.pp = pp_from(a); } },
            "list-style" => cur_ls = attr(a, "name").map(String::from),
            "list-level-style-number" | "list-level-style-bullet" | "list-level-style-image" => if let Some(l) = cur_ls.clone() { numbered.entry(l).or_insert(n == "list-level-style-number"); },
            "page-layout" => cur_layout = attr(a, "name").map(String::from),
            "page-layout-properties" => if let Some(l) = &cur_layout { let w = attr(a, "page-width").and_then(len_pt); let h = attr(a, "page-height").and_then(len_pt); let m = attr(a, "margin-left").or_else(|| attr(a, "margin")).and_then(len_pt).or_else(|| attr(a, "margin-top").and_then(len_pt));
                let mm = |p: f32| (p / 2.83465).round().clamp(1., 2000.) as u16; if let (Some(w), Some(h)) = (w, h) { layouts.insert(l.clone(), Page { w_mm: mm(w), h_mm: mm(h), margin_mm: m.map_or(25, mm) }); } },
            "master-page" => if master_layout.is_none() { master_layout = attr(a, "page-layout-name").map(String::from); },
            _ => {} },
        Ev::End(n) => match n.as_str() { "style" => cur = None, "default-style" => in_default = false, "list-style" => cur_ls = None, "page-layout" => cur_layout = None, _ => {} },
        _ => {} } }
    // pass 2: body, header / footer, meta
    let mut doc = Doc::default(); let mut paras: Vec<Para> = vec![]; let mut props = Props::default();
    if let Some(p) = master_layout.as_ref().and_then(|l| layouts.get(l)).or_else(|| layouts.values().next()) { doc.page = *p; }
    let (mut in_text, mut hf, mut in_pn, mut in_meta) = (false, 0u8, false, false); // hf: 1 header, 2 footer
    let (mut hf_text, mut head, mut foot) = (String::new(), String::new(), String::new());
    let (mut p, mut inp, mut p_tp, mut stack, mut link) = (Para::default(), false, TP::default(), Vec::<TP>::new(), None::<String>);
    let (mut row, mut cell, mut in_cell) = (Vec::<Vec<Run>>::new(), Vec::<Run>::new(), false);
    let (mut lists, mut item_first) = (Vec::<(bool, u32)>::new(), false);
    let (mut in_frame, mut alt, mut img, mut in_title, mut in_bin, mut bin) = (false, String::new(), None::<(Vec<u8>, u32, u32)>, false, false, String::new());
    let (mut meta_tag, mut keywords) = (String::new(), Vec::<String>::new());
    for ev in evs { match ev {
        Ev::Start(n, a) => match n.as_str() {
            "meta" => in_meta = true, "text" if !in_text && hf == 0 => in_text = true,
            "header" => { hf = 1; hf_text.clear(); } "footer" => { hf = 2; hf_text.clear(); }
            "page-number" if hf > 0 => { hf_text.push_str("{page}"); in_pn = true; }
            "s" if hf > 0 => hf_text.push_str(&" ".repeat(attr(&a, "c").and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).min(200))),
            "tab" if hf > 0 => hf_text.push(' '),
            "page-count" if hf > 0 => { hf_text.push_str("{pages}"); in_pn = true; }
            "p" | "h" if hf > 0 => { if !hf_text.is_empty() && !hf_text.ends_with(' ') { hf_text.push(' '); } }
            "list" if in_text => lists.push((attr(&a, "style-name").and_then(|s| numbered.get(s)).copied().unwrap_or(false), 0)),
            "list-item" if in_text => { if let Some(l) = lists.last_mut() { l.1 += 1; } item_first = true; }
            "p" | "h" if in_text => { inp = true; p = Para::default(); let sn = attr(&a, "style-name").unwrap_or("").to_string();
                let (tp, pp) = resolve(&map, &sn); let st = if n == "h" { Style::from_level(attr(&a, "outline-level").and_then(|v| v.parse().ok()).unwrap_or(1)) } else { builtin_style(&map, &sn) };
                p.style = st; p.align = pp.align.unwrap_or_default(); p.before = pp.before.filter(|v| *v > 0); p.after = pp.after.filter(|v| *v > 0); p.spacing = pp.spacing.filter(|v| *v != 100); p.page_break = pp.page_break.unwrap_or(false);
                p.left = pp.left.unwrap_or(0); p.first = pp.first.unwrap_or(0); p_tp = if st == Style::Normal { tp } else { TP::default() }; stack.clear(); link = None;
                if item_first { item_first = false; if let Some((num, k)) = lists.last() { p.runs.push(Run::plain(&if *num { format!("{k}. ") } else { "\u{2022} ".to_string() })); p.left = p.left.max(18 * lists.len() as u16); } } }
            "span" if inp => { let (tp, _) = resolve(&map, attr(&a, "style-name").unwrap_or("")); let mut t = stack.last().cloned().unwrap_or_else(|| p_tp.clone()); merge_tp(&mut t, &tp); stack.push(t); }
            "a" if inp => link = attr(&a, "href").map(String::from),
            "tab" if inp => p.runs.push(run_of("\t".into(), stack.last().unwrap_or(&p_tp), &link)),
            "line-break" if inp => p.runs.push(run_of("\n".into(), stack.last().unwrap_or(&p_tp), &link)),
            "s" if inp => { let k = attr(&a, "c").and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).min(500); p.runs.push(run_of(" ".repeat(k), stack.last().unwrap_or(&p_tp), &link)); }
            "frame" if in_text => { in_frame = true; alt.clear(); img = None; }
            "image" if in_frame => { let w = attr(&a, "width").and_then(len_pt); let _ = w;
                if let (Some(h), Some(z)) = (attr(&a, "href").filter(|h| !h.starts_with("http")), zip) { if let Ok(Some(data)) = zipio::read(z, h) { let (pw, ph) = omni_common::image::size(&data).unwrap_or((1, 1)); img = Some((data, pw, ph)); } } }
            "binary-data" if in_frame => { in_bin = true; bin.clear(); }
            "title" | "desc" if in_frame => in_title = true,
            "table-row" if in_text => row.clear(), "table-cell" if in_text => { in_cell = true; cell.clear(); }
            "title" | "subject" | "creator" | "initial-creator" | "keyword" if in_meta => meta_tag = n.clone(),
            _ => {} },
        Ev::End(n) => match n.as_str() {
            "meta" => in_meta = false, "text" if hf == 0 && in_text => in_text = false,
            "header" => { head = hf_text.trim().to_string(); hf = 0; } "footer" => { foot = hf_text.trim().to_string(); hf = 0; } "page-number" | "page-count" => in_pn = false,
            "span" => { stack.pop(); } "a" => link = None, "list" => { lists.pop(); }
            "title" | "desc" => { in_title = false; if in_meta { meta_tag.clear(); } } "binary-data" => { in_bin = false; let data = b64_decode(&bin); if !data.is_empty() { let (pw, ph) = omni_common::image::size(&data).unwrap_or((1, 1)); img = Some((data, pw, ph)); } }
            "frame" if in_frame => { in_frame = false; if let Some((data, w, h)) = img.take() { let ip = Image { data: std::sync::Arc::new(data), w, h, alt: std::mem::take(&mut alt) }; if inp { p.image = Some(ip); } else { paras.push(Para { image: Some(ip), ..Default::default() }); } } }
            "p" | "h" if inp && in_text => { inp = false; let img_p = p.image.take(); p.normalize();
                if in_cell { if !cell.is_empty() { cell.push(Run::plain(" ")); } cell.extend(std::mem::take(&mut p.runs)); } else {
                    if !p.runs.is_empty() || img_p.is_none() { paras.push(std::mem::take(&mut p)); } if let Some(i) = img_p { paras.push(Para { image: Some(i), ..Default::default() }); } } }
            "table-cell" if in_text => { in_cell = false; row.push(std::mem::take(&mut cell)); }
            "table-row" if in_text => { let mut t = Para { table: true, ..Default::default() }; for (i, c) in row.drain(..).enumerate() { if i > 0 { t.runs.push(Run::plain("\t")); } t.runs.extend(c); } t.normalize(); paras.push(t); }
            "subject" | "creator" | "initial-creator" | "keyword" if in_meta => meta_tag.clear(),
            _ => {} },
        Ev::Text(t) => {
            if in_bin { bin.push_str(&t); } else if in_title { alt.push_str(&t); }
            else if hf > 0 { if !in_pn { hf_text.push_str(&t); } }
            else if inp && in_text && !in_frame { p.runs.push(run_of(t, stack.last().unwrap_or(&p_tp), &link)); }
            else if in_meta && !meta_tag.is_empty() { let t = t.trim().to_string(); match meta_tag.as_str() { "title" => props.title = t, "subject" => props.subject = t, "creator" => { if props.author.is_empty() { props.author = t; } } "initial-creator" => props.author = t, _ => keywords.push(t) } }
        } } }
    if paras.is_empty() { paras.push(Para::default()); }
    props.keywords = keywords.join(", "); doc.paras = paras; doc.header = head; doc.footer = foot; doc.props = props; doc
}

/// `.odt`, `.ott` (zip) and also `.sxw`: content.xml, styles.xml and meta.xml are read together.
pub fn read(d: &[u8]) -> Result<Doc, String> {
    let content = zipio::read(d, "content.xml")?.ok_or("ODF: content.xml missing")?; let mut evs = vec![];
    for part in ["styles.xml", "content.xml", "meta.xml"] { let bytes = if part == "content.xml" { Some(content.clone()) } else { zipio::read(d, part).ok().flatten() }; if let Some(b) = bytes { evs.extend(xml::parse(&String::from_utf8_lossy(&b))); } }
    Ok(read_events(evs, Some(d)))
}
/// `.fodt`: one XML file (pictures are base64 inside `office:binary-data`).
pub fn read_flat(d: &[u8]) -> Result<Doc, String> {
    let s = String::from_utf8_lossy(d); if !s.contains("office:document") && !s.contains("<document") { return Err("FODT: not an OpenDocument flat XML file".into()); }
    Ok(read_events(xml::parse(&s), None))
}

// ---------- writing ----------
#[derive(Default)]
struct Auto { text: Vec<(String, String)>, para: Vec<(String, String)>, tmap: HashMap<String, String>, pmap: HashMap<String, String> }
impl Auto {
    fn text(&mut self, props: String) -> String { if let Some(n) = self.tmap.get(&props) { return n.clone(); } let n = format!("T{}", self.text.len() + 1); self.tmap.insert(props.clone(), n.clone()); self.text.push((n.clone(), props)); n }
    fn para(&mut self, parent: &str, props: String) -> String { let key = format!("{parent}|{props}"); if let Some(n) = self.pmap.get(&key) { return n.clone(); } let n = format!("P{}", self.para.len() + 1); self.pmap.insert(key, n.clone()); self.para.push((n.clone(), format!("{parent}|{props}"))); n }
}
fn pt_str(v: f32) -> String { let s = format!("{v:.2}"); s.trim_end_matches('0').trim_end_matches('.').to_string() }
fn text_props(r: &Run) -> String {
    let mut o = String::new();
    if r.bold { o.push_str(" fo:font-weight=\"bold\" style:font-weight-asian=\"bold\" style:font-weight-complex=\"bold\""); }
    if r.italic { o.push_str(" fo:font-style=\"italic\" style:font-style-asian=\"italic\" style:font-style-complex=\"italic\""); }
    if r.underline || (r.link.is_some() && r.color.is_none()) { o.push_str(" style:text-underline-style=\"solid\" style:text-underline-width=\"auto\" style:text-underline-color=\"font-color\""); }
    if r.strike { o.push_str(" style:text-line-through-style=\"solid\""); }
    if let Some(s) = r.size { o.push_str(&format!(" fo:font-size=\"{s}pt\" style:font-size-asian=\"{s}pt\" style:font-size-complex=\"{s}pt\"")); }
    if let Some(c) = r.color.or(r.link.as_ref().map(|_| 0x0563C1)) { o.push_str(&format!(" fo:color=\"#{c:06X}\"")); }
    if let Some(h) = r.highlight { o.push_str(&format!(" fo:background-color=\"#{h:06X}\"")); }
    match r.script { 1 => o.push_str(" style:text-position=\"super 58%\""), 2 => o.push_str(" style:text-position=\"sub 58%\""), _ => {} }
    if let Some(f) = r.font.as_deref().filter(|f| !f.is_empty()) { let f = esc(f); o.push_str(&format!(" fo:font-family=\"{f}\" style:font-family-asian=\"{f}\" style:font-family-complex=\"{f}\"")); }
    if let Some(s) = r.spacing { o.push_str(&format!(" fo:letter-spacing=\"{}pt\"", pt_str(s as f32 / 2.))); }
    o
}
fn para_props(p: &Para) -> String {
    let mut o = String::new();
    match p.align { Align::Center => o.push_str(" fo:text-align=\"center\""), Align::Right => o.push_str(" fo:text-align=\"end\""), Align::Justify => o.push_str(" fo:text-align=\"justify\""), Align::Left => {} }
    if let Some(v) = p.before { o.push_str(&format!(" fo:margin-top=\"{v}pt\"")); } if let Some(v) = p.after { o.push_str(&format!(" fo:margin-bottom=\"{v}pt\"")); }
    if let Some(s) = p.spacing { o.push_str(&format!(" fo:line-height=\"{s}%\"")); } if p.page_break { o.push_str(" fo:break-before=\"page\""); }
    if p.left > 0 { o.push_str(&format!(" fo:margin-left=\"{}pt\"", p.left)); } if p.first != 0 { o.push_str(&format!(" fo:text-indent=\"{}pt\"", p.first)); }
    o
}
/// Text with ODF whitespace rules: runs of spaces, tabs and line breaks need elements.
fn odf_text(s: &str) -> String {
    let mut o = String::new(); let cs: Vec<char> = s.chars().collect(); let mut i = 0;
    while i < cs.len() { match cs[i] { '\t' => o.push_str("<text:tab/>"), '\n' | '\u{b}' => o.push_str("<text:line-break/>"),
        ' ' => { let mut j = i; while j < cs.len() && cs[j] == ' ' { j += 1; } let k = j - i; if i > 0 && k == 1 && cs[i - 1] != ' ' { o.push(' '); } else if i == 0 && k == 1 && cs.len() == 1 { o.push(' '); } else { if i > 0 && cs[i - 1] != ' ' { o.push(' '); o.push_str(&if k > 1 { format!("<text:s text:c=\"{}\"/>", k - 1) } else { String::new() }); } else { o.push_str(&format!("<text:s text:c=\"{k}\"/>")); } } i = j - 1; }
        c if (c as u32) < 32 || c == '\u{fffe}' || c == '\u{ffff}' => {}, c => o.push_str(&esc(&c.to_string())) } i += 1; }
    o
}
fn hf_xml(t: &str) -> String { hf_parts(t).into_iter().map(|p| match p { HfPart::Text(s) => odf_text(s), HfPart::Page => "<text:page-number text:select-page=\"current\">1</text:page-number>".into(), HfPart::Pages => "<text:page-count>1</text:page-count>".into() }).collect() }

struct Written { styles: String, content: String, meta: String, images: Vec<(String, Vec<u8>)>, flat: String }
fn build(d: &Doc, flat: bool) -> Written {
    let mut auto = Auto::default(); let mut body = String::new(); let mut images: Vec<(String, Vec<u8>)> = vec![]; let text_w_cm = (d.page.w_mm.saturating_sub(2 * d.page.margin_mm)).max(10) as f32 / 10.;
    let spans = |auto: &mut Auto, runs: &[Run]| -> String { let mut o = String::new(); for r in runs { if r.text.is_empty() { continue; } let props = text_props(r); let inner = odf_text(&r.text);
        let inner = if props.is_empty() { inner } else { format!("<text:span text:style-name=\"{}\">{inner}</text:span>", auto.text(props)) };
        o.push_str(&match &r.link { Some(l) => format!("<text:a xlink:type=\"simple\" xlink:href=\"{}\">{inner}</text:a>", esc(l)), None => inner }); } o };
    let mut idx = 0; let mut prev_table = false;
    for (i, p) in d.paras.iter().enumerate() {
        if p.table { let cells = p.cells();
            if !prev_table { let n = d.paras[i..].iter().take_while(|q| q.table).map(|q| q.cells().len()).max().unwrap_or(1); body.push_str(&format!("<table:table table:name=\"Table{i}\"><table:table-column table:number-columns-repeated=\"{n}\"/>")); }
            body.push_str("<table:table-row>"); for c in &cells { body.push_str(&format!("<table:table-cell office:value-type=\"string\"><text:p>{}</text:p></table:table-cell>", spans(&mut auto, c))); } body.push_str("</table:table-row>");
            prev_table = true; if !d.paras.get(i + 1).map_or(false, |q| q.table) { body.push_str("</table:table>"); prev_table = false; } continue; }
        let (parent, tag) = match p.style { Style::Title => ("Title", "p"), Style::H1 => ("Heading_20_1", "h"), Style::H2 => ("Heading_20_2", "h"), Style::H3 => ("Heading_20_3", "h"), Style::Quote => ("Quotations", "p"), Style::Code => ("Preformatted_20_Text", "p"), Style::Normal => ("Standard", "p") };
        let pn = auto.para(parent, para_props(p)); let open = if tag == "h" { format!("<text:h text:style-name=\"{pn}\" text:outline-level=\"{}\">", p.style.level()) } else { format!("<text:p text:style-name=\"{pn}\">") };
        body.push_str(&open);
        if let Some(im) = &p.image { idx += 1; let ext = omni_common::image::ext(&im.data).unwrap_or("png"); let name = format!("Pictures/image{idx}.{ext}"); let (w, h) = (im.w.max(1) as f32 * 2.54 / 96., im.h.max(1) as f32 * 2.54 / 96.); let k = if w > text_w_cm { text_w_cm / w } else { 1. };
            let src = if flat { format!("<office:binary-data>{}</office:binary-data>", b64_encode(&im.data)) } else { images.push((name.clone(), im.data.to_vec())); String::new() };
            body.push_str(&format!("<draw:frame draw:name=\"image{idx}\" text:anchor-type=\"as-char\" svg:width=\"{:.3}cm\" svg:height=\"{:.3}cm\"><draw:image{} xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\">{src}</draw:image><svg:title>{}</svg:title></draw:frame>", w * k, h * k, if flat { String::new() } else { format!(" xlink:href=\"{name}\"") }, esc(&im.alt))); }
        body.push_str(&spans(&mut auto, &p.runs)); body.push_str(if tag == "h" { "</text:h>" } else { "</text:p>" });
    }
    // named styles (what Title, Heading n, Quotations and Preformatted Text look like)
    let tw = |sz: u32, bold: bool| format!("<style:text-properties fo:font-size=\"{sz}pt\" style:font-size-asian=\"{sz}pt\" style:font-size-complex=\"{sz}pt\"{}/>", if bold { " fo:font-weight=\"bold\" style:font-weight-asian=\"bold\" style:font-weight-complex=\"bold\"" } else { "" });
    let mut named = String::from("<style:default-style style:family=\"paragraph\"><style:paragraph-properties fo:orphans=\"2\" fo:widows=\"2\"/><style:text-properties fo:font-size=\"11pt\" style:font-size-asian=\"11pt\" style:font-size-complex=\"11pt\" fo:font-family=\"Calibri\" style:font-family-asian=\"Malgun Gothic\" style:font-family-complex=\"Calibri\"/></style:default-style>\
        <style:style style:name=\"Standard\" style:family=\"paragraph\" style:class=\"text\"/>");
    named.push_str(&format!("<style:style style:name=\"Title\" style:family=\"paragraph\" style:parent-style-name=\"Standard\" style:class=\"chapter\"><style:paragraph-properties fo:margin-top=\"0pt\" fo:margin-bottom=\"6pt\" fo:keep-with-next=\"always\"/>{}</style:style>", tw(28, true)));
    for (n, sz) in [(1, 20), (2, 16), (3, 13)] { named.push_str(&format!("<style:style style:name=\"Heading_20_{n}\" style:display-name=\"Heading {n}\" style:family=\"paragraph\" style:parent-style-name=\"Standard\" style:default-outline-level=\"{n}\" style:class=\"text\"><style:paragraph-properties fo:margin-top=\"12pt\" fo:margin-bottom=\"4pt\" fo:keep-with-next=\"always\"/>{}</style:style>", tw(sz, true))); }
    named.push_str("<style:style style:name=\"Quotations\" style:family=\"paragraph\" style:parent-style-name=\"Standard\" style:class=\"html\"><style:paragraph-properties fo:margin-left=\"36pt\" fo:margin-right=\"36pt\"/><style:text-properties fo:font-style=\"italic\" style:font-style-asian=\"italic\" style:font-style-complex=\"italic\"/></style:style>");
    named.push_str("<style:style style:name=\"Preformatted_20_Text\" style:display-name=\"Preformatted Text\" style:family=\"paragraph\" style:parent-style-name=\"Standard\" style:class=\"html\"><style:text-properties fo:font-family=\"Consolas\" style:font-family-asian=\"Consolas\" fo:font-size=\"10pt\" style:font-size-asian=\"10pt\"/></style:style>");
    let autos_c: String = auto.text.iter().map(|(n, p)| format!("<style:style style:name=\"{n}\" style:family=\"text\"><style:text-properties{p}/></style:style>", p = p)).collect::<String>()
        + &auto.para.iter().map(|(n, key)| { let (parent, props) = key.split_once('|').unwrap_or(("Standard", "")); format!("<style:style style:name=\"{n}\" style:family=\"paragraph\" style:parent-style-name=\"{parent}\">{}</style:style>", if props.is_empty() { String::new() } else { format!("<style:paragraph-properties{props}/>") }) }).collect::<String>();
    let (w, h, m) = (d.page.w_mm, d.page.h_mm, d.page.margin_mm);
    let page_auto = format!("<style:page-layout style:name=\"pm1\"><style:page-layout-properties fo:page-width=\"{w}mm\" fo:page-height=\"{h}mm\" style:print-orientation=\"{}\" fo:margin-top=\"{m}mm\" fo:margin-bottom=\"{m}mm\" fo:margin-left=\"{m}mm\" fo:margin-right=\"{m}mm\"/>\
        <style:header-style><style:header-footer-properties fo:min-height=\"0mm\" fo:margin-bottom=\"3mm\"/></style:header-style><style:footer-style><style:header-footer-properties fo:min-height=\"0mm\" fo:margin-top=\"3mm\"/></style:footer-style></style:page-layout>", if w > h { "landscape" } else { "portrait" });
    let hf = |tag: &str, t: &str| if t.is_empty() { String::new() } else { format!("<style:{tag}><text:p text:style-name=\"Standard\">{}</text:p></style:{tag}>", hf_xml(t)) };
    let master = format!("<style:master-page style:name=\"Standard\" style:page-layout-name=\"pm1\">{}{}</style:master-page>", hf("header", &d.header), hf("footer", &d.footer));
    let pr = &d.props; let mut meta = String::from("<meta:generator>OmniDoc</meta:generator>");
    for (tag, v) in [("dc:title", &pr.title), ("dc:subject", &pr.subject), ("meta:initial-creator", &pr.author), ("dc:creator", &pr.author)] { if !v.is_empty() { meta.push_str(&format!("<{tag}>{}</{tag}>", esc(v))); } }
    for k in pr.keywords.split(',').map(str::trim).filter(|k| !k.is_empty()) { meta.push_str(&format!("<meta:keyword>{}</meta:keyword>", esc(k))); }
    let head = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>";
    let styles = format!("{head}<office:document-styles {NS} office:version=\"1.2\"><office:styles>{named}</office:styles><office:automatic-styles>{page_auto}</office:automatic-styles><office:master-styles>{master}</office:master-styles></office:document-styles>");
    let content = format!("{head}<office:document-content {NS} office:version=\"1.2\"><office:automatic-styles>{autos_c}</office:automatic-styles><office:body><office:text>{body}</office:text></office:body></office:document-content>");
    let metax = format!("{head}<office:document-meta {NS} office:version=\"1.2\"><office:meta>{meta}</office:meta></office:document-meta>");
    let flat_xml = if flat { format!("{head}<office:document {NS} office:version=\"1.2\" office:mimetype=\"{MIME_ODT}\"><office:meta>{meta}</office:meta><office:styles>{named}</office:styles><office:automatic-styles>{page_auto}{autos_c}</office:automatic-styles><office:master-styles>{master}</office:master-styles><office:body><office:text>{body}</office:text></office:body></office:document>") } else { String::new() };
    Written { styles, content, meta: metax, images, flat: flat_xml }
}
fn zip_out(d: &Doc, mime: &str) -> Vec<u8> {
    let w = build(d, false); let mut z = zipio::Writer::new(); z.add("mimetype", mime.as_bytes());
    let mut man = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" manifest:version=\"1.2\"><manifest:file-entry manifest:full-path=\"/\" manifest:media-type=\"{mime}\" manifest:version=\"1.2\"/>");
    for f in ["content.xml", "styles.xml", "meta.xml"] { man.push_str(&format!("<manifest:file-entry manifest:full-path=\"{f}\" manifest:media-type=\"text/xml\"/>")); }
    for (n, _) in &w.images { man.push_str(&format!("<manifest:file-entry manifest:full-path=\"{n}\" manifest:media-type=\"{}\"/>", if n.ends_with("jpg") || n.ends_with("jpeg") { "image/jpeg" } else if n.ends_with("gif") { "image/gif" } else { "image/png" })); }
    man.push_str("</manifest:manifest>"); z.add("META-INF/manifest.xml", man.as_bytes());
    z.add("content.xml", w.content.as_bytes()); z.add("styles.xml", w.styles.as_bytes()); z.add("meta.xml", w.meta.as_bytes()); for (n, b) in &w.images { z.add(n, b); }
    z.finish()
}
pub fn write(d: &Doc) -> Vec<u8> { zip_out(d, MIME_ODT) }
/// `.ott`: the same document with the template media type.
pub fn write_template(d: &Doc) -> Vec<u8> { zip_out(d, MIME_OTT) }
/// `.fodt`: flat XML.
pub fn write_flat(d: &Doc) -> Vec<u8> { build(d, true).flat.into_bytes() }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn base64_and_units() { for n in 0..9usize { let v: Vec<u8> = (0..n as u8).map(|x| x.wrapping_mul(37)).collect(); assert_eq!(b64_decode(&b64_encode(&v)), v); } assert_eq!(b64_encode(b"Man"), "TWFu"); assert_eq!(len_pt("1in"), Some(72.)); assert!((len_pt("2.54cm").unwrap() - 72.).abs() < 0.01); assert_eq!(len_pt("12pt"), Some(12.)); assert!(len_pt("big").is_none()); }
    #[test] fn whitespace_rules() { assert_eq!(odf_text("a  b"), "a <text:s text:c=\"1\"/>b"); assert_eq!(odf_text("a\tb\nc"), "a<text:tab/>b<text:line-break/>c"); assert_eq!(odf_text("  x"), "<text:s text:c=\"2\"/>x"); }
}
