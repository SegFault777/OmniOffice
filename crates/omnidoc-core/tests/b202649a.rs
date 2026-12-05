// SPDX-License-Identifier: GPL-3.0-only
//! OmniDoc features of build 202649a: script, highlight, font, paragraph spacing, page break, properties, date/time.
use omnidoc_core::{cmd, edit::*, formats, model::*, zipio};

fn rich() -> Doc {
    let mut e = Editor::new(Doc::from_plain("E = mc2 and H2O\nSecond paragraph\nThird")); e.anchor = Some((0, 5)); e.cur = (0, 7); e.toggle_script(1); e.anchor = Some((0, 13)); e.cur = (0, 14); e.toggle_script(2);
    e.anchor = Some((0, 0)); e.cur = (0, 3); e.set_highlight(Some(0x92D050)); e.anchor = Some((1, 0)); e.cur = (1, 6); e.set_font(Some("Malgun Gothic".into())); e.anchor = None;
    e.cur = (1, 0); e.set_space_before(12); e.set_space_after(6); e.cur = (2, 0); e.toggle_page_break();
    e.set_props(Props { title: "Annual <report> & plan".into(), author: "홍길동".into(), subject: "S".into(), keywords: "a, b".into() }); e.doc
}
#[test] fn editor_ops() {
    let d = rich(); let r = &d.paras[0].runs; let find = |t: &str| r.iter().find(|x| x.text == t).unwrap_or_else(|| panic!("{t}: {r:?}"));
    assert_eq!(find("c2").script, 1); assert_eq!(find("2").script, 2); assert_eq!(find("E =").highlight, Some(0x92D050)); assert_eq!(d.paras[1].runs[0].font.as_deref(), Some("Malgun Gothic"));
    assert_eq!((d.paras[1].before, d.paras[1].after, d.paras[2].page_break, d.paras[0].page_break), (Some(12), Some(6), true, false));
    let mut e = Editor::new(d); e.anchor = Some((0, 5)); e.cur = (0, 7); e.toggle_script(1); // applying the same script to the same text again turns it off
    assert!(e.doc.paras[0].runs.iter().all(|x| x.script != 1), "{:?}", e.doc.paras[0].runs); e.anchor = None;
    e.cur = (2, 0); e.toggle_page_break(); assert!(!e.doc.paras[2].page_break); e.undo(); assert!(e.doc.paras[2].page_break); e.set_space_before(0); assert_eq!(e.doc.paras[2].before, None);
}
#[test] fn formats_keep_everything() {
    let d = rich();
    for ext in ["omd", "docx"] { let b = formats::save(ext, &d).unwrap(); let back = formats::load(ext, &b).unwrap(); assert_eq!(back, d, "{ext}"); }
    let z = formats::save("docx", &d).unwrap(); let x = String::from_utf8(zipio::read(&z, "word/document.xml").unwrap().unwrap()).unwrap(); let core = String::from_utf8(zipio::read(&z, "docProps/core.xml").unwrap().unwrap()).unwrap();
    assert!(x.contains("w:vertAlign w:val=\"superscript\"") && x.contains("w:vertAlign w:val=\"subscript\"") && x.contains("w:fill=\"92D050\"") && x.contains("w:rFonts w:ascii=\"Malgun Gothic\"") && x.contains("w:before=\"240\" w:after=\"120\"") && x.contains("<w:pageBreakBefore/>"), "{x}");
    assert!(core.contains("<dc:title>Annual &lt;report&gt; &amp; plan</dc:title>") && core.contains("<dc:creator>홍길동</dc:creator>"), "{core}");
    // Word's own constructs: named highlight colours and a stand-alone page-break paragraph are understood
    let doc = "<?xml version=\"1.0\"?><w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body><w:p><w:r><w:rPr><w:highlight w:val=\"yellow\"/></w:rPr><w:t>marked</w:t></w:r></w:p><w:p><w:pPr><w:spacing w:before=\"100\" w:after=\"60\" w:line=\"360\" w:lineRule=\"auto\"/></w:pPr><w:r><w:t>spaced</w:t></w:r></w:p></w:body></w:document>";
    let mut zz = zipio::Writer::new(); zz.add("word/document.xml", doc.as_bytes()); let back = formats::load("docx", &zz.finish()).unwrap();
    assert_eq!(back.paras[0].runs[0].highlight, Some(0xFFFF00)); assert_eq!((back.paras[1].before, back.paras[1].after, back.paras[1].spacing), (Some(5), Some(3), Some(150)));
}
#[test] fn date_and_time_commands() {
    for (id, needle) in [("date.iso", "-"), ("date.ko", "년"), ("date.kolong", "요일"), ("time.24", ":"), ("time.ko", "시")] { let mut e = Editor::new(Doc::from_plain("x ")); e.cur = (0, 2); assert!(cmd::exec(&mut e, id), "{id}"); let t = e.doc.paras[0].text(); assert!(t.len() > 3 && t.contains(needle), "{id}: {t}"); }
    assert!(cmd::COMMANDS.iter().any(|c| c.id == "page.break") && cmd::search("superscript").iter().any(|c| c.id == "script.super"));
}
