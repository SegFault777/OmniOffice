// SPDX-License-Identifier: GPL-3.0-only
//! Word 97-2003 writer: round trip through our own reader; with `OMNI_DOC_OUT=<dir>` the sample documents are also written
//! to disk so that tools/interop_doc.py can open them with LibreOffice, antiword and catdoc.
use omnidoc_core::{docwrite, formats, legacy, model::*};

pub fn sample() -> Doc {
    let mut d = Doc::default();
    d.paras.clear();
    let mut t = Para::plain("Title line"); t.style = Style::Title; t.align = Align::Center; d.paras.push(t);
    let mut h = Para::plain("Heading one"); h.style = Style::H1; d.paras.push(h);
    let mut p = Para::plain(""); p.runs = vec![
        Run { text: "Plain, ".into(), ..Default::default() }, Run { text: "bold".into(), bold: true, ..Default::default() }, Run { text: " ".into(), ..Default::default() },
        Run { text: "italic".into(), italic: true, ..Default::default() }, Run { text: " ".into(), ..Default::default() }, Run { text: "underline".into(), underline: true, ..Default::default() },
        Run { text: " ".into(), ..Default::default() }, Run { text: "strike".into(), strike: true, ..Default::default() }, Run { text: " red 18pt ".into(), color: Some(0xFF0000), size: Some(18), ..Default::default() },
        Run { text: "E=mc".into(), ..Default::default() }, Run { text: "2".into(), script: 1, ..Default::default() }, Run { text: " H".into(), ..Default::default() }, Run { text: "2".into(), script: 2, ..Default::default() },
        Run { text: "O ".into(), ..Default::default() }, Run { text: "marked".into(), highlight: Some(0xFFFF00), ..Default::default() }, Run { text: " ".into(), ..Default::default() },
        Run { text: "Serif".into(), font: Some("Times New Roman".into()), ..Default::default() }, Run { text: " 한글 테스트 \u{1F600}".into(), ..Default::default() }];
    p.before = Some(12); p.after = Some(6); p.spacing = Some(150); p.align = Align::Justify; d.paras.push(p);
    d.paras.push(Para::plain("Second line\nafter a line break"));
    let mut pb = Para::plain("On a new page"); pb.page_break = true; d.paras.push(pb);
    let mut c = Para::plain("fn main() {}"); c.style = Style::Code; d.paras.push(c);
    let mut tb = Para::plain("a\tb\tc"); tb.table = true; d.paras.push(tb);
    for i in 0..120 { d.paras.push(Para::plain(&format!("Filler paragraph {i} to need several formatting pages"))); }
    d.header = "Header text".into(); d.footer = "Page {page} of {pages}".into();
    d.props = Props { title: "Sample title".into(), author: "Omni Author".into(), subject: "Subject".into(), keywords: "one, two".into() };
    d
}

#[test] fn round_trip_text() {
    let d = sample(); let b = docwrite::write_doc(&d).unwrap();
    assert_eq!(&b[..8], &[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]);
    let r = legacy::read_doc(&b).unwrap();
    let want: Vec<String> = d.paras.iter().map(|p| p.text().replace('\n', " ")).collect();
    let got: Vec<String> = r.paras.iter().map(|p| p.text()).collect();
    assert_eq!(got.len(), want.len(), "paragraph count");
    for (g, w) in got.iter().zip(&want) { assert_eq!(g, w); }
    if let Ok(dir) = std::env::var("OMNI_DOC_OUT") { std::fs::create_dir_all(&dir).unwrap(); std::fs::write(format!("{dir}/sample.doc"), &b).unwrap();
        std::fs::write(format!("{dir}/empty.doc"), docwrite::write_doc(&Doc::default()).unwrap()).unwrap();
        for ext in ["docx", "odt", "rtf", "html", "md"] { std::fs::write(format!("{dir}/sample_{ext}.{ext}"), formats::save(ext, &d).unwrap()).unwrap(); }
        let mut nh = sample(); nh.header.clear(); nh.footer.clear(); nh.props = Props::default(); std::fs::write(format!("{dir}/noheader.doc"), docwrite::write_doc(&nh).unwrap()).unwrap(); }
}
#[test] fn through_formats_table() {
    let d = sample(); let b = formats::save("doc", &d).unwrap(); assert!(formats::load("doc", &b).is_ok());
    let w = formats::save_warnings("doc", &d); assert!(w.iter().any(|x| x.contains("tables")));
}

fn rich() -> Doc {
    let mut d = sample(); d.paras.truncate(8); d.paras[2].left = 36; d.paras[2].first = -18; d.paras.push(Para { image: Some(Image { data: std::sync::Arc::new(png_1x1()), w: 1, h: 1, alt: "dot 한글".into() }), ..Default::default() });
    d.paras.push(Para { runs: vec![Run { text: "link text".into(), link: Some("https://example.org/a?b=1&c=2".into()), ..Default::default() }, Run { text: "  two  spaces\tand tab".into(), ..Default::default() }], ..Default::default() }); d.page = Page { w_mm: 297, h_mm: 210, margin_mm: 20 }; d
}
fn png_1x1() -> Vec<u8> { vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1F, 0x15, 0xC4, 0x89, 0, 0, 0, 13, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8, 0xFF, 0xFF, 0x3F, 0, 5, 0xFE, 2, 0xFE, 0xA7, 0x35, 0x81, 0x84, 0, 0, 0, 0, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82] }
fn same_formatting(a: &Doc, b: &Doc) {
    assert_eq!(a.header, b.header); assert_eq!(a.footer, b.footer); assert_eq!(a.props, b.props); assert_eq!(a.page, b.page); assert_eq!(a.paras.len(), b.paras.len());
    for (i, (p, q)) in a.paras.iter().zip(&b.paras).enumerate() {
        assert_eq!((p.style, p.align, p.table, p.before, p.after, p.spacing, p.page_break, p.left, p.first, p.image.is_some()), (q.style, q.align, q.table, q.before, q.after, q.spacing, q.page_break, q.left, q.first, q.image.is_some()), "paragraph {i}");
        assert_eq!(p.text().replace('\n', "\u{b}"), q.text().replace('\n', "\u{b}"), "text {i}");
        // formatting per character
        let chars = |x: &Para| -> Vec<(char, bool, bool, bool, bool, Option<u8>, Option<u32>, Option<u32>, u8, Option<String>, Option<String>)> { x.runs.iter().flat_map(|r| r.text.chars().map(move |c| (c, r.bold, r.italic, r.underline, r.strike, r.size, r.color, r.highlight, r.script, r.font.clone(), r.link.clone()))).collect() };
        let (cp, cq) = (chars(p), chars(q)); assert_eq!(cp.len(), cq.len()); for (k, (x, y)) in cp.iter().zip(&cq).enumerate() { if x.0 != '\n' { assert_eq!(x, y, "paragraph {i} char {k}"); } }
    }
}
#[test] fn odt_round_trip_keeps_formatting() {
    let d = rich(); for ext in ["odt", "ott", "fodt"] { let b = formats::save(ext, &d).unwrap(); let r = formats::load(ext, &b).unwrap_or_else(|e| panic!("{ext}: {e}")); same_formatting(&d, &r); }
}
#[test] fn odt_family_is_written_when_asked() {
    if let Ok(dir) = std::env::var("OMNI_DOC_OUT") { let d = rich(); std::fs::create_dir_all(&dir).unwrap(); for ext in ["odt", "ott", "fodt"] { std::fs::write(format!("{dir}/rich.{ext}"), formats::save(ext, &d).unwrap()).unwrap(); } }
}
#[test] fn odt_reader_survives_foreign_files() {
    // a file as LibreOffice writes it: styles with parents, a heading with an automatic style, list, tab, spaces
    let x = r##"<office:document xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0"><office:automatic-styles><style:style style:name="P1" style:family="paragraph" style:parent-style-name="Heading_20_1"><style:paragraph-properties fo:text-align="center"/></style:style><style:style style:name="T1" style:family="text"><style:text-properties fo:font-weight="bold" fo:color="#ff0000"/></style:style><text:list-style style:name="L1"><text:list-level-style-number text:level="1"/></text:list-style></office:automatic-styles><office:body><office:text><text:h text:style-name="P1" text:outline-level="1">Head</text:h><text:p>a<text:tab/>b<text:s text:c="3"/><text:span text:style-name="T1">red</text:span></text:p><text:list text:style-name="L1"><text:list-item><text:p>one</text:p></text:list-item><text:list-item><text:p>two</text:p></text:list-item></text:list></office:text></office:body></office:document>"##;
    let d = formats::load("fodt", x.as_bytes()).unwrap(); assert_eq!(d.paras[0].style, Style::H1); assert_eq!(d.paras[0].align, Align::Center); assert_eq!(d.paras[1].text(), "a\tb   red"); assert!(d.paras[1].runs.last().unwrap().bold && d.paras[1].runs.last().unwrap().color == Some(0xFF0000));
    assert_eq!((d.paras[2].text().as_str(), d.paras[3].text().as_str()), ("1. one", "2. two")); assert!(formats::load("fodt", b"not xml").is_err());
}
#[test] fn foreign_odt() {
    let Ok(path) = std::env::var("OMNI_ODT_IN") else { return }; // set by tools/interop_lo.py: an ODT written by LibreOffice from sample()
    let d = formats::load("odt", &std::fs::read(path).unwrap()).unwrap(); let want = sample();
    assert_eq!(d.paras.iter().filter(|p| !p.table).map(|p| p.text().replace('\u{b}', " ")).take(4).collect::<Vec<_>>(), want.paras.iter().take(4).map(|p| p.text().replace('\n', " ")).collect::<Vec<_>>());
    assert_eq!(d.paras[0].style, Style::Title); assert_eq!(d.paras[1].style, Style::H1); let r = &d.paras[2].runs; assert!(r.iter().any(|x| x.bold && x.text == "bold") && r.iter().any(|x| x.italic) && r.iter().any(|x| x.strike) && r.iter().any(|x| x.size == Some(18) && x.color == Some(0xFF0000)));
    assert!(r.iter().any(|x| x.script == 1) && r.iter().any(|x| x.script == 2) && r.iter().any(|x| x.highlight.is_some()), "super/subscript and highlight survive LibreOffice");
    assert_eq!(d.paras[2].align, Align::Justify); assert_eq!(d.paras[2].before, Some(12)); assert!(d.paras.iter().any(|p| p.page_break));
    assert_eq!(d.header, "Header text"); assert!(d.footer.contains("{page}"), "{}", d.footer); assert_eq!((d.page.w_mm, d.page.h_mm), (210, 297)); assert_eq!(d.props.title, "Sample title"); assert_eq!(d.props.author, "Omni Author");
}

#[test] fn cleanup_sort_and_margin() {
    use omnidoc_core::edit::{natural_cmp, Editor};
    let mut e = Editor::new(Doc { paras: vec![Para::plain("b  item 10  "), Para::plain(""), Para::plain(""), Para::plain("a   item 2"), Para::plain("A item 1"), Para::plain("")], ..Default::default() });
    let (sp, empty) = e.cleanup(); assert_eq!((sp, empty), (5, 1), "{}", e.msg); assert_eq!(e.doc.paras.iter().map(|p| p.text()).collect::<Vec<_>>(), vec!["b item 10", "", "a item 2", "A item 1", ""]);
    e.cur = (2, 0); e.anchor = Some((3, 3)); assert_eq!(e.sort_paragraphs(false), 2); assert_eq!(e.doc.paras[2].text(), "A item 1"); e.anchor = Some((3, 3)); e.cur = (0, 0); assert_eq!(e.sort_paragraphs(true), 4); assert_eq!(e.doc.paras[0].text(), "b item 10");
    e.anchor = None; assert_eq!(e.sort_paragraphs(false), 0); e.cur = (0, 0); e.change_left(24); e.change_left(24); assert_eq!(e.doc.paras[0].left, 48); e.change_left(-100); assert_eq!(e.doc.paras[0].left, 0);
    assert_eq!(natural_cmp("item2", "item10"), std::cmp::Ordering::Less); assert_eq!(natural_cmp("B", "a"), std::cmp::Ordering::Greater); assert_eq!(natural_cmp("a01", "a1"), std::cmp::Ordering::Equal.then(std::cmp::Ordering::Equal));
}
#[test] fn page_count_field_round_trips() {
    use omnidoc_core::model::{hf_parts, HfPart};
    assert_eq!(hf_parts("A {page} of {pages} {x}"), vec![HfPart::Text("A "), HfPart::Page, HfPart::Text(" of "), HfPart::Pages, HfPart::Text(" {"), HfPart::Text("x}")]);
    let d = sample(); for ext in ["docx", "odt", "fodt"] { let r = formats::load(ext, &formats::save(ext, &d).unwrap()).unwrap(); assert_eq!(r.footer, "Page {page} of {pages}", "{ext}"); }
}
#[test] fn foreign_docx_page_fields() {
    let Ok(path) = std::env::var("OMNI_DOCX_IN") else { return }; // a DOCX written by LibreOffice (tools/interop_lo.py); its footer has PAGE and NUMPAGES fields
    let d = formats::load("docx", &std::fs::read(path).unwrap()).unwrap(); assert_eq!(d.footer.replace(' ', ""), "Page{page}of{pages}".replace(' ', ""), "{:?}", d.footer); assert_eq!(d.header, "Header text");
}
