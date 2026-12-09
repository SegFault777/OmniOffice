// SPDX-License-Identifier: GPL-3.0-only
//! OpenDocument presentations (.odp). Read and write: slide order, titles, bullets, text boxes and speaker notes.
//! Not kept: pictures, shapes without text, formatting, transitions, animations, masters and themes.
use crate::{Deck, Shape, ShapeKind, Slide};
use omni_common::xml::{self, attr, esc, Ev};
use omni_common::zipio;

const MAX_SLIDES: usize = 10_000;
struct Frame { class: String, paras: Vec<String> }
/// Opens an .odp file.
pub fn read(d: &[u8]) -> Result<Deck, String> {
    let x = zipio::read(d, "content.xml")?.ok_or("ODP: no content.xml (not an OpenDocument file)")?; let x = String::from_utf8_lossy(&x);
    if let Some(m) = zipio::read(d, "mimetype")? { if !String::from_utf8_lossy(&m).contains("presentation") { return Err("ODP: this OpenDocument file is not a presentation".into()); } }
    let mut slides: Vec<Slide> = vec![]; let (mut page, mut in_notes) = (false, false); let mut frames: Vec<Frame> = vec![]; let mut notes: Vec<String> = vec![];
    let (mut in_p, mut para) = (false, String::new()); let mut depth_frames = 0usize;
    let mut finish = |slides: &mut Vec<Slide>, frames: &mut Vec<Frame>, notes: &mut Vec<String>| {
        let mut s = Slide::default(); let mut loose: Vec<String> = vec![];
        for f in frames.drain(..) { match f.class.as_str() { "title" => if s.title.is_empty() { s.title = f.paras.join(" "); }, "subtitle" | "outline" => s.bullets.extend(f.paras), "page" | "handout" => {} _ => loose.extend(f.paras) } }
        for p in loose { if s.title.is_empty() { s.title = p; } else { s.bullets.push(p); } }
        s.notes = notes.drain(..).collect::<Vec<_>>().join("\n"); slides.push(s);
    };
    for ev in xml::parse(&x) { match ev {
        Ev::Start(n, a) => match n.as_str() {
            "page" => { page = true; frames.clear(); notes.clear(); }
            "notes" if page => in_notes = true,
            "frame" if page => { depth_frames += 1; frames.push(Frame { class: attr(&a, "class").unwrap_or("").to_string(), paras: vec![] }); }
            "p" | "h" if page => { in_p = true; para.clear(); }
            "s" if in_p => para.push(' '), "tab" if in_p => para.push(' '), "line-break" if in_p => para.push(' '),
            _ => {} },
        Ev::Text(t) if in_p => para.push_str(&t),
        Ev::End(n) => match n.as_str() {
            "p" | "h" if in_p => { in_p = false; let t = para.trim().to_string(); if !t.is_empty() { if in_notes { if frames.last().map_or(false, |f| f.class == "notes") { notes.push(t); } } else if let Some(f) = frames.last_mut() { f.paras.push(t); } } }
            "frame" if page => { depth_frames = depth_frames.saturating_sub(1); if in_notes && depth_frames == 0 { /* notes frames are consumed in place */ } else if in_notes { } }
            "notes" => { in_notes = false; if let Some(i) = frames.iter().rposition(|f| f.class == "notes") { frames.truncate(i); } }
            "page" if page => { page = false; if slides.len() < MAX_SLIDES { finish(&mut slides, &mut frames, &mut notes); } }
            _ => {} },
        _ => {} } }
    if slides.is_empty() { return Err("ODP: no slides found".into()); }
    // 4:3 or 16:9: the page size of the first page layout in styles.xml
    let mut four_three = false;
    if let Some(st) = zipio::read(d, "styles.xml").ok().flatten() { for ev in xml::parse(&String::from_utf8_lossy(&st)) { if let Ev::Start(n, a) = ev { if n == "page-layout-properties" {
        let cmv = |k: &str| attr(&a, k).and_then(|v| v.trim_end_matches("cm").parse::<f32>().ok()); if let (Some(w), Some(h)) = (cmv("page-width"), cmv("page-height")) { four_three = h > 0. && w / h < 1.5; break; } } } } }
    Ok(Deck { slides, four_three, ..Deck::default() })
}
const W: f32 = 28.0; const H: f32 = 15.75;
fn cm(v: f32) -> String { format!("{v:.3}cm") }
fn frame(class: Option<&str>, x: f32, y: f32, w: f32, h: f32, body: &str) -> String { format!("<draw:frame{} svg:x=\"{}\" svg:y=\"{}\" svg:width=\"{}\" svg:height=\"{}\"><draw:text-box>{body}</draw:text-box></draw:frame>", class.map_or(String::new(), |c| format!(" presentation:class=\"{c}\"")), cm(x), cm(y), cm(w), cm(h)) }
/// Writes an .odp file; the second value lists what could not be kept.
pub fn write(deck: &Deck) -> Result<(Vec<u8>, Vec<String>), String> {
    let (pw, ph) = if deck.four_three { (W, 21.0) } else { (W, H) };
    let mut warn = vec![]; let mut pages = String::new(); let (mut lost_shapes, mut lost_pics) = (0, 0);
    for (i, s) in deck.slides.iter().enumerate() {
        pages.push_str(&format!("<draw:page draw:name=\"page{}\" draw:style-name=\"dp1\" draw:master-page-name=\"Default\">", i + 1));
        pages.push_str(&frame(Some("title"), 1.4, 0.8, pw - 2.8, 2.6, &format!("<text:p>{}</text:p>", esc(&s.title))));
        if !s.bullets.is_empty() { pages.push_str(&frame(Some("outline"), 1.4, 3.8, pw - 2.8, ph - 5.2, &format!("<text:list>{}</text:list>", s.bullets.iter().map(|b| format!("<text:list-item><text:p>{}</text:p></text:list-item>", esc(b))).collect::<String>()))); }
        for sh in &s.shapes { if sh.text.trim().is_empty() { if sh.kind == ShapeKind::Image { lost_pics += 1; } else { lost_shapes += 1; } continue; } let Shape { x, y, w, h, .. } = sh; pages.push_str(&frame(None, x * pw, y * ph, (w * pw).max(1.), (h * ph).max(0.8), &sh.text.lines().map(|l| format!("<text:p>{}</text:p>", esc(l))).collect::<String>())); }
        if !s.notes.trim().is_empty() { pages.push_str(&format!("<presentation:notes><draw:page-thumbnail presentation:class=\"page\"/>{}</presentation:notes>", frame(Some("notes"), 2., 9., pw - 4., 5., &s.notes.lines().map(|l| format!("<text:p>{}</text:p>", esc(l))).collect::<String>()))); }
        pages.push_str("</draw:page>");
    }
    if lost_pics > 0 { warn.push(format!("{lost_pics} pictures were not saved in .odp")); } if lost_shapes > 0 { warn.push(format!("{lost_shapes} shapes without text were not saved in .odp")); }
    let ns = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" xmlns:presentation=\"urn:oasis:names:tc:opendocument:xmlns:presentation:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\"";
    let content = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><office:document-content {ns} office:version=\"1.2\"><office:automatic-styles><style:style style:name=\"dp1\" style:family=\"drawing-page\"/></office:automatic-styles><office:body><office:presentation>{pages}</office:presentation></office:body></office:document-content>");
    let styles = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><office:document-styles {ns} office:version=\"1.2\"><office:automatic-styles><style:page-layout style:name=\"PM1\"><style:page-layout-properties fo:margin-top=\"0cm\" fo:margin-bottom=\"0cm\" fo:margin-left=\"0cm\" fo:margin-right=\"0cm\" fo:page-width=\"{pw}cm\" fo:page-height=\"{ph}cm\" style:print-orientation=\"landscape\"/></style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name=\"Default\" style:page-layout-name=\"PM1\" draw:style-name=\"dp1\"/></office:master-styles></office:document-styles>");
    let manifest = "<?xml version=\"1.0\" encoding=\"UTF-8\"?><manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" manifest:version=\"1.2\"><manifest:file-entry manifest:full-path=\"/\" manifest:media-type=\"application/vnd.oasis.opendocument.presentation\"/><manifest:file-entry manifest:full-path=\"content.xml\" manifest:media-type=\"text/xml\"/><manifest:file-entry manifest:full-path=\"styles.xml\" manifest:media-type=\"text/xml\"/></manifest:manifest>";
    let mut z = zipio::Writer::new(); z.add("mimetype", b"application/vnd.oasis.opendocument.presentation"); z.add("content.xml", content.as_bytes()); z.add("styles.xml", styles.as_bytes()); z.add("META-INF/manifest.xml", manifest.as_bytes());
    Ok((z.finish(), warn))
}
#[cfg(test)]
mod tests { use super::*;
    fn sample() -> Deck {
        let mut d = Deck::from_markdown("# Title one\n- first <point>\n- second & more\n> Say hello\n> then go\n\n---\n# 한글 제목\n- 불릿\n"); let mut sh = Shape::new(ShapeKind::TextBox); sh.text = "Loose box\nline two".into(); d.slides[1].shapes.push(sh); d.slides[1].shapes.push(Shape::new(ShapeKind::Ellipse)); d
    }
    #[test] fn roundtrip() {
        let (b, warn) = write(&sample()).unwrap(); assert_eq!(warn, ["1 shapes without text were not saved in .odp"]);
        let d = read(&b).unwrap(); assert_eq!(d.slides.len(), 2); let s = &d.slides[0]; assert_eq!((s.title.as_str(), s.bullets.as_slice(), s.notes.as_str()), ("Title one", &["first <point>".to_string(), "second & more".to_string()][..], "Say hello\nthen go"));
        let t = &d.slides[1]; assert_eq!(t.title, "한글 제목"); assert_eq!(t.bullets, ["불릿", "Loose box", "line two"]);
    }
    #[test] fn robust() {
        use std::time::Duration; let (b, _) = write(&sample()).unwrap();
        omni_common::fuzz::check(&b, 202648, 3000, Duration::from_secs(3), |d| { let _ = read(d); }).unwrap();
        for d in [&b""[..], b"PK", &[0u8; 100][..]] { assert!(read(d).is_err()); }
    }
}
