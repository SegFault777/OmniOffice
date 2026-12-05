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
    d.header = "Header text".into(); d.footer = "Page {page}".into();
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
