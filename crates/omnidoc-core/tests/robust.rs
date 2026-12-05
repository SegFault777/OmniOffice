// SPDX-License-Identifier: GPL-3.0-only
//! Robustness: damaged files must produce an error or a document, never a panic or a hang (build 202648a).
use omni_common::fuzz;
use omnidoc_core::{edit::*, formats, model::*, zipio};
use std::time::Duration;

fn cfb(s: &[(&str, Vec<u8>)]) -> Vec<u8> { omnidoc_core::cfb::write(s).unwrap() }
/// Word binary with several pieces: (compressed 8-bit text?, text). Text is stored from offset 0x800 on.
fn word(pieces: &[(bool, &str)]) -> Vec<u8> {
    let (mut wd, mut cps, mut pcds, mut off, mut cp) = (vec![0u8; 0x800], vec![0u32], vec![], 0x800usize, 0u32);
    for (comp, t) in pieces {
        let bytes: Vec<u8> = if *comp { t.chars().map(|c| match c { '‘' => 0x91, '’' => 0x92, c => c as u8 }).collect() } else { t.encode_utf16().flat_map(|c| c.to_le_bytes()).collect() };
        let n = if *comp { bytes.len() } else { bytes.len() / 2 } as u32; cp += n; cps.push(cp);
        let fc = if *comp { (off as u32 * 2) | 0x4000_0000 } else { off as u32 };
        pcds.extend([0u8, 0]); pcds.extend(fc.to_le_bytes()); pcds.extend([0u8, 0]); wd.extend(&bytes); off += bytes.len();
    }
    let set = |v: &mut Vec<u8>, o: usize, x: u32| v[o..o + 4].copy_from_slice(&x.to_le_bytes());
    wd[0..2].copy_from_slice(&0xA5ECu16.to_le_bytes()); wd[0x0A..0x0C].copy_from_slice(&0x0200u16.to_le_bytes());
    let mut plc: Vec<u8> = cps.iter().flat_map(|c| c.to_le_bytes()).collect(); plc.extend(pcds);
    let mut clx = vec![2u8]; clx.extend((plc.len() as u32).to_le_bytes()); clx.extend(plc);
    set(&mut wd, 0x4C, cp); set(&mut wd, 0x1A2, 0); set(&mut wd, 0x1A6, clx.len() as u32);
    cfb(&[("WordDocument", wd), ("1Table", clx)])
}
#[test] fn doc_pieces_cp1252_tables_fields() {
    let pieces = [(true, "It‘s caf\u{e9}\r"), (false, "한글 문서\r"),
                  (true, "x\u{7}y\u{7}\u{7}"), (true, "see \u{13} HYPERLINK \"http://a\" \u{14}link\u{15} end\r")];
    let d = formats::load("doc", &word(&pieces)).unwrap();
    assert_eq!(d.plain(), "It‘s café\n한글 문서\nx\ty\nsee link end\n");
    assert!(formats::load("doc", b"junk").is_err());
}
/// HWP record: tag 10 bits, level 10 bits, size 12 bits.
fn rec(tag: u32, level: u32, payload: &[u8]) -> Vec<u8> {
    let mut v = if payload.len() < 0xFFF { ((tag | level << 10 | (payload.len() as u32) << 20)).to_le_bytes().to_vec() } else { let mut h = (tag | level << 10 | 0xFFF << 20).to_le_bytes().to_vec(); h.extend((payload.len() as u32).to_le_bytes()); h };
    v.extend(payload); v
}
fn hwp_text(t: &str) -> Vec<u8> { let mut u: Vec<u16> = t.encode_utf16().collect(); u.push(13); u.iter().flat_map(|c| c.to_le_bytes()).collect() }
fn hwp(flags: u32, paras: &[&str]) -> Vec<u8> {
    let mut fh = vec![0u8; 256]; fh[..17].copy_from_slice(b"HWP Document File"); fh[36..40].copy_from_slice(&flags.to_le_bytes());
    let mut sec = vec![]; for t in paras { sec.extend(rec(66, 0, &[0u8; 22])); sec.extend(rec(67, 1, &hwp_text(t))); }
    if flags & 1 != 0 { sec = miniz_oxide::deflate::compress_to_vec(&sec, 6); }
    cfb(&[("FileHeader", fh), ("Section0", sec)])
}
fn png(w: u32, h: u32) -> Vec<u8> { let mut v = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13, b'I', b'H', b'D', b'R']; v.extend(w.to_be_bytes()); v.extend(h.to_be_bytes()); v.extend([8, 6, 0, 0, 0, 0, 0, 0, 0]); v }
/// A document that uses most features: styles, table, link, spacing, header/footer, page setup, picture.
fn rich() -> Doc {
    let mut e = Editor::new(Doc::from_plain("Title\nIntro with a link and 한글 text\nSecond paragraph")); e.cur = (0, 0); e.set_style(Style::H1);
    e.anchor = Some((1, 13)); e.cur = (1, 17); e.set_link(Some("https://example.org/x?a=1&b=2".into())); e.cur = (2, 6); e.anchor = None; e.set_line_spacing(Some(150));
    e.cur = (2, 0); e.anchor = Some((2, 6)); e.toggle(Fmt::Bold); e.set_color(Some(0xC00000)); e.set_char_spacing(4); e.anchor = None;
    e.cur = (2, 16); e.insert("\n"); e.insert_table(3, 3); for (k, c) in ["a", "b", "c", "1", "2", "3", "x", "y", "z"].iter().enumerate() { e.insert(c); if k % 3 != 2 || k < 8 { e.table_tab(false); } }
    let _ = e.insert_image(png(4, 4), "alt"); e.set_header("Head"); e.set_footer("Page {page}"); e.set_page(Page::A5.landscape());
    e.doc
}
/// Number of damaged variants per format; `OMNI_FUZZ=50000 cargo test --test robust` runs a much longer campaign.
fn n() -> usize { std::env::var("OMNI_FUZZ").ok().and_then(|v| v.parse().ok()).unwrap_or(1500) }
fn run(name: &str, ext: &str, bytes: &[u8]) { let e = ext.to_string(); fuzz::check(bytes, 202647, n(), Duration::from_secs(3), move |d| formats::load(&e, d)).unwrap_or_else(|m| panic!("{name}: {m}")); }

#[test] fn container_and_text_formats() {
    let d = rich();
    for ext in ["docx", "omd", "odt", "rtf", "md"] { let b = formats::save(ext, &d).unwrap(); assert!(formats::load(ext, &b).is_ok(), "{ext} sample must load"); run(ext, ext, &b); }
}
#[test] fn legacy_binary_formats() {
    let doc = word(&[(true, "Plain ‘quoted’ text\r"), (false, "한글 유니코드\r")]); assert!(formats::load("doc", &doc).is_ok()); run("doc", "doc", &doc);
    let h = hwp(0, &["첫 문단", "둘째 문단"]); assert!(formats::load("hwp", &h).is_ok()); run("hwp", "hwp", &h);
    let hz = hwp(1, &["compressed", "문단"]); assert!(formats::load("hwp", &hz).is_ok()); run("hwp-compressed", "hwp", &hz);
}
#[test] fn xml_based_formats() {
    let mut z = zipio::Writer::new(); z.add("Contents/section0.xml", "<?xml version=\"1.0\"?><hs:sec xmlns:hs=\"x\" xmlns:hp=\"y\"><hp:p><hp:run><hp:t>한글 문단</hp:t></hp:run></hp:p></hs:sec>".as_bytes()); let hwpx = z.finish();
    assert!(formats::load("hwpx", &hwpx).is_ok()); run("hwpx", "hwpx", &hwpx);
    let hml = "<HWPML><BODY><SECTION><P><TEXT><CHAR>문단 하나</CHAR></TEXT></P></SECTION></BODY></HWPML>".as_bytes(); run("hml", "hml", hml);
    run("abw", "abw", "<abiword><section><p>Hello <c>there</c></p></section></abiword>".as_bytes());
    run("rtf-raw", "rtf", br"{\rtf1\ansi{\fonttbl{\f0 Arial;}}\pard\b Bold\b0 and {\i italic}\par \u54620?\u44544?\par}");
}
#[test] fn hostile_inputs() {
    // not a zip / not a compound file / empty / one byte: errors, no panic
    for ext in ["docx", "odt", "hwpx", "doc", "hwp", "omd", "docm", "sxw"] { for d in [&b""[..], b"x", b"PK\x03\x04", &[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1][..], &[0u8; 600][..]] { let _ = formats::load(ext, d); } }
    // a "zip bomb": 300 MB of zeros deflated to a few hundred KB must be refused, not inflated
    let zeros = vec![0u8; 300 << 20]; let packed = miniz_oxide::deflate::compress_to_vec(&zeros, 1); drop(zeros);
    let mut z = vec![]; let name = b"word/document.xml"; let crc = 0u32;
    let mut local = vec![0x50, 0x4b, 3, 4, 20, 0, 0, 0, 8, 0, 0, 0, 0, 0]; local.extend(crc.to_le_bytes()); local.extend((packed.len() as u32).to_le_bytes()); local.extend((300u32 << 20).to_le_bytes()); local.extend((name.len() as u16).to_le_bytes()); local.extend([0, 0]); local.extend(name); local.extend(&packed); z.extend(&local);
    let cd = z.len(); z.extend([0x50, 0x4b, 1, 2, 20, 0, 20, 0, 0, 0, 8, 0, 0, 0, 0, 0]); z.extend(crc.to_le_bytes()); z.extend((packed.len() as u32).to_le_bytes()); z.extend((300u32 << 20).to_le_bytes()); z.extend((name.len() as u16).to_le_bytes()); z.extend([0u8; 12]); z.extend(0u32.to_le_bytes()); z.extend(name);
    let cdl = z.len() - cd; z.extend([0x50, 0x4b, 5, 6, 0, 0, 0, 0, 1, 0, 1, 0]); z.extend((cdl as u32).to_le_bytes()); z.extend((cd as u32).to_le_bytes()); z.extend([0, 0]);
    let t = std::time::Instant::now(); let r = formats::load("docx", &z); assert!(r.is_err(), "bomb must be refused"); assert!(t.elapsed() < Duration::from_secs(20), "{:?}", t.elapsed());
}

#[test] fn newer_text_readers() {
    // PDF with a ToUnicode map, an object stream and a Flate content stream, Windows Write, UOF, Pages
    let content = "BT /F1 12 Tf 72 700 Td (Hello PDF) Tj 0 -14 Td <0001> Tj ET";
    let pdf = format!("%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Kids [3 0 R] >>\nendobj\n3 0 obj\n<< /Type /Page /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>\nendobj\n4 0 obj\n<< /Length {} >>\nstream\n{}\nendstream\nendobj\n5 0 obj\n<< /Type /Font /Subtype /Type0 /ToUnicode 6 0 R >>\nendobj\n6 0 obj\n<< /Length 90 >>\nstream\n1 beginbfchar\n<0001> <D55C>\nendbfchar\nendstream\nendobj\ntrailer << /Root 1 0 R >>\n%%EOF", content.len(), content).into_bytes();
    assert!(formats::load("pdf", &pdf).is_ok()); run("pdf", "pdf", &pdf);
    let mut w = vec![0u8; 128]; w[0] = 0x31; w[1] = 0xBE; w[14..18].copy_from_slice(&140u32.to_le_bytes()); w.extend(b"Write file\r\nline 2   padding"); assert!(formats::load("wri", &w).is_ok()); run("wri", "wri", &w);
    let uof = "<uof:UOFDocument xmlns:uof=\"u\"><x:段落><x:文本串>text</x:文本串></x:段落></uof:UOFDocument>".as_bytes(); assert!(formats::load("uof", uof).is_ok()); run("uof", "uof", uof);
    let mut z = zipio::Writer::new(); z.add("index.xml", "<d><sf:p xmlns:sf=\"s\">Pages text</sf:p></d>".as_bytes()); let pg = z.finish(); assert!(formats::load("pages", &pg).is_ok()); run("pages", "pages", &pg);
    let wps = word(&[(true, "Works text\r")]); run("wps", "wps", &wps);
}
