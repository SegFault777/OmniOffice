// SPDX-License-Identifier: GPL-3.0-only
//! Tests for the OmniDoc features of build 202647b (core only; the UI just calls these).
use omnidoc_core::{cmd, edit::*, formats, model::*, zipio};

fn linked() -> Doc {
    let mut e = Editor::new(Doc::from_plain("See the docs for details."));
    e.anchor = Some((0, 8)); e.cur = (0, 12); e.set_link(Some("https://example.org/a_(b)?x=1".into()));
    e.doc
}
#[test] fn hyperlinks() {
    let mut e = Editor::new(linked());
    assert_eq!(e.link_at((0, 9)).as_deref(), Some("https://example.org/a_(b)?x=1"));
    // addresses with %, spaces and parentheses survive OMD
    let mut odd = Editor::new(Doc::from_plain("odd")); odd.select_all(); odd.set_link(Some("http://x/a%20b c)%29".into())); let back = formats::load("omd", &formats::save("omd", &odd.doc).unwrap()).unwrap(); assert_eq!(back.paras[0].runs[0].link.as_deref(), Some("http://x/a%20b c)%29")); assert_eq!(e.link_at((0, 3)), None); assert_eq!(e.link_at((0, 12)), None);
    // typing right after a link does not extend it
    e.cur = (0, 12); e.insert("X"); assert_eq!(e.link_at((0, 12)), None); e.cur = (0, 10); e.insert("Y"); assert_eq!(e.link_at((0, 10)).is_some(), true, "typing inside a link stays in it");
    // no selection + address = insert the address as a link; None removes the link at the cursor
    let mut e = Editor::new(Doc::from_plain("x ")); e.cur = (0, 2); e.set_link(Some("https://a.b".into())); assert_eq!(e.doc.plain(), "x https://a.b\n"); assert!(e.link_at((0, 5)).is_some());
    e.cur = (0, 5); e.set_link(None); assert_eq!(e.link_at((0, 5)), None); e.undo(); assert!(e.link_at((0, 5)).is_some());
    for ext in ["omd", "docx"] { let d = linked(); let back = formats::load(ext, &formats::save(ext, &d).unwrap()).unwrap(); assert_eq!(back, d, "{ext}"); }
    // plain Markdown keeps the link as [text](url)
    let md = String::from_utf8(formats::save("md", &linked()).unwrap()).unwrap(); assert!(md.contains("[docs](https://example.org/a_(b%29?x=1)"), "{md}");
    let back = formats::load("md", b"A [site **bold**](https://x.y/z) and [not a link] (no).").unwrap();
    let links: Vec<_> = back.paras[0].runs.iter().filter(|r| r.link.is_some()).map(|r| (r.text.clone(), r.bold)).collect(); assert_eq!(links, [("site ".to_string(), false), ("bold".to_string(), true)]);
    assert!(back.paras[0].text().contains("[not a link] (no)."));
    // the docx really contains a w:hyperlink and an external relationship
    let z = formats::save("docx", &linked()).unwrap(); let x = String::from_utf8(zipio::read(&z, "word/document.xml").unwrap().unwrap()).unwrap(); let r = String::from_utf8(zipio::read(&z, "word/_rels/document.xml.rels").unwrap().unwrap()).unwrap();
    assert!(x.contains("<w:hyperlink r:id=\"rIdLnk1\"") && r.contains("TargetMode=\"External\"") && r.contains("a_(b)?x=1"), "{x}\n{r}");
}
#[test] fn toc_clear_paste_plain() {
    let mut e = Editor::new(Doc::from_plain("Intro\nA\nB\nC\nD\nE")); for (i, s) in [(1, Style::H1), (2, Style::H2), (3, Style::H2), (4, Style::H1), (5, Style::H3)] { e.cur = (i, 0); e.set_style(s); }
    e.cur = (0, 5); assert_eq!(e.insert_toc(), 5);
    let t: Vec<String> = e.doc.paras.iter().map(|p| p.text()).collect(); assert_eq!(&t[..7], ["Intro", "Table of Contents", "1 A", "    1.1 B", "    1.2 C", "2 D", "        2.1.1 E"]); // a level skipped under 2 (H1 -> H3) is numbered as an implied 2.1
    assert_eq!(Editor::new(Doc::from_plain("none")).insert_toc(), 0);
    // clear formatting keeps text, style and link
    let mut e = Editor::new(linked()); e.select_all(); e.toggle(Fmt::Bold); e.change_size(4); e.set_color(Some(0xFF0000)); e.change_char_spacing(4); e.set_align(Align::Center); e.set_line_spacing(Some(150)); e.set_style(Style::H2);
    e.clear_formatting(); let p = &e.doc.paras[0]; assert_eq!(p.text(), "See the docs for details."); assert_eq!((p.style, p.align, p.spacing), (Style::H2, Align::Left, None));
    assert!(p.runs.iter().all(|r| !r.bold && r.size.is_none() && r.color.is_none() && r.spacing.is_none()) && p.runs.iter().any(|r| r.link.is_some()));
    // paste unformatted
    let mut e = Editor::new(Doc::from_plain("bold")); e.select_all(); e.toggle(Fmt::Bold); e.cur = (0, 4); e.anchor = None; e.insert_plain(" plain"); assert_eq!(e.doc.paras[0].runs.len(), 2); assert!(e.doc.paras[0].runs[0].bold && !e.doc.paras[0].runs[1].bold);
    e.insert("!"); assert_eq!(e.doc.paras[0].runs.last().unwrap().bold, false);
}
#[test] fn spacing_and_page_roundtrip() {
    let mut e = Editor::new(Doc::from_plain("tight\nloose")); e.anchor = Some((0, 0)); e.cur = (0, 5); e.set_char_spacing(-3); e.cur = (1, 0); e.set_line_spacing(Some(150));
    e.set_page(Page::LETTER.landscape()); e.set_header("Report - confidential"); e.set_footer("Page {page} of N <&>");
    let d = e.doc.clone(); assert_eq!(d.paras[0].runs[0].spacing, Some(-3)); assert_eq!(d.paras[1].spacing, Some(150));
    for ext in ["omd", "docx"] { let back = formats::load(ext, &formats::save(ext, &d).unwrap()).unwrap(); assert_eq!(back, d, "{ext}"); }
    let z = formats::save("docx", &d).unwrap(); let f = String::from_utf8(zipio::read(&z, "word/footer1.xml").unwrap().unwrap()).unwrap(); assert!(f.contains("PAGE") && f.contains("&lt;&amp;&gt;"), "{f}");
    let x = String::from_utf8(zipio::read(&z, "word/document.xml").unwrap().unwrap()).unwrap(); assert!(x.contains("w:orient=\"landscape\"") && x.contains("w:line=\"360\"") && x.contains("<w:spacing w:val=\"-30\"/>"), "{x}");
    // undo restores the page setup
    e.undo(); assert_eq!(e.doc.footer, ""); 
    assert_eq!((Page::A4.w_mm, Page::A4.landscape().w_mm, Page::A4.landscape().portrait()), (210, 297, Page::A4));
    // omd directives are plain text lines
    let omd = String::from_utf8(zipio::read(&formats::save("omd", &d).unwrap(), "content.md").unwrap().unwrap()).unwrap(); assert!(omd.starts_with("<!-- page: 279x216 25 -->\n<!-- header: Report - confidential -->"), "{omd}");
    assert!(omd.contains("{s150}loose") && omd.contains("<span t=-3>tight</span>"), "{omd}");
}
#[test] fn docx_complex_page_field_and_foreign_header() {
    // a Word-style header: complex PAGE field with cached result, plus a text run; refs by type
    let doc = "<?xml version=\"1.0\"?><w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><w:body><w:p><w:r><w:t>Body</w:t></w:r></w:p><w:sectPr><w:headerReference w:type=\"first\" r:id=\"rId9\"/><w:headerReference w:type=\"default\" r:id=\"rId7\"/><w:footerReference w:type=\"default\" r:id=\"rId8\"/><w:pgSz w:w=\"8391\" w:h=\"11906\"/><w:pgMar w:top=\"1134\" w:right=\"1134\" w:bottom=\"1134\" w:left=\"1134\"/></w:sectPr></w:body></w:document>";
    let rels = "<?xml version=\"1.0\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId7\" Type=\"x/header\" Target=\"header2.xml\"/><Relationship Id=\"rId8\" Type=\"x/footer\" Target=\"footer2.xml\"/><Relationship Id=\"rId9\" Type=\"x/header\" Target=\"header9.xml\"/></Relationships>";
    let w = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"";
    let ftr = format!("<w:ftr {w}><w:p><w:r><w:t xml:space=\"preserve\">Page </w:t></w:r><w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText xml:space=\"preserve\"> PAGE \\* MERGEFORMAT </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>7</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r><w:r><w:t xml:space=\"preserve\"> / x</w:t></w:r></w:p></w:ftr>");
    let mut z = zipio::Writer::new(); z.add("word/document.xml", doc.as_bytes()); z.add("word/_rels/document.xml.rels", rels.as_bytes());
    z.add("word/header2.xml", format!("<w:hdr {w}><w:p><w:r><w:t>Title</w:t></w:r></w:p><w:p><w:fldSimple w:instr=\" PAGE \"><w:r><w:t>3</w:t></w:r></w:fldSimple></w:p></w:hdr>").as_bytes()); z.add("word/header9.xml", format!("<w:hdr {w}><w:p><w:r><w:t>FIRST</w:t></w:r></w:p></w:hdr>").as_bytes()); z.add("word/footer2.xml", ftr.as_bytes());
    let d = formats::load("docx", &z.finish()).unwrap();
    assert_eq!((d.header.as_str(), d.footer.as_str()), ("Title {page}", "Page {page} / x"));
    assert_eq!(d.page, Page { w_mm: 148, h_mm: 210, margin_mm: 20 });
}
#[test] fn table_sum_and_korean_stats() {
    let mut e = Editor::new(Doc::default()); e.insert_table(3, 3);
    for (i, row) in [["Item", "Qty", "Price"], ["Pen", "2", "1,250.5"], ["Ink", "3", "10"]].iter().enumerate() { e.cur = (i, 0); for (k, c) in row.iter().enumerate() { e.insert(c); if k < 2 { e.table_tab(false); } } }
    e.cur = (1, 0); assert!(e.table_sum_row()); assert_eq!(e.doc.paras[3].text(), "Sum\t5\t1260.5"); assert!(e.doc.paras[3].table);
    assert!(!Editor::new(Doc::from_plain("text")).table_sum_row());
    let mut t = Editor::new(Doc::default()); t.insert_table(1, 2); t.insert("a"); assert!(!t.table_sum_row(), "nothing numeric");
    let e = Editor::new(Doc::from_plain("한글 abc\n둘")); let s = e.stats(); assert_eq!((s.bytes_kr, s.manuscript_pages), (2 * 2 + 1 + 3 + 2 * 1, 1)); // 한글(4) + space + abc + 둘(2)
    assert_eq!(Editor::new(Doc::from_plain(&"가".repeat(201))).stats().manuscript_pages, 2);
}
