// SPDX-License-Identifier: GPL-3.0-only
//! Readers for older or less common word processor files (text only, read only):
//! Microsoft Write (.wri), UOF (.uof), Apple Pages ('09 XML and 2013+ IWA packages, .pages), and the Word-compatible kind of .wps.
use crate::model::{Doc, Para};
use crate::{formats, legacy};
use omni_common::{cfb::Cfb, zipio};

fn r16(d: &[u8], o: usize) -> usize { d.get(o..o + 2).map_or(0, |x| u16::from_le_bytes([x[0], x[1]]) as usize) }
fn r32(d: &[u8], o: usize) -> usize { d.get(o..o + 4).map_or(0, |x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]) as usize) }
fn doc_from_text(t: &str) -> Doc { let paras: Vec<Para> = t.split(['\n', '\u{2029}']).map(|l| Para::plain(&l.chars().filter(|c| !c.is_control() || *c == '\t').filter(|c| *c != '\u{FFFC}').collect::<String>())).collect(); Doc { paras: if paras.is_empty() { vec![Para::default()] } else { paras }, ..Default::default() } }

/// Microsoft Write: 128 byte header (id 0xBE31 / 0xBE32), text from byte 128 to the offset in the header, Windows-1252.
pub fn read_wri(d: &[u8]) -> Result<Doc, String> {
    if !matches!(r16(d, 0), 0xBE31 | 0xBE32) { return Err("WRI: not a Microsoft Write file".into()); }
    let end = r32(d, 14).min(d.len()); if end <= 128 { return Err("WRI: the file contains no text".into()); }
    let t: String = d[128..end].iter().map(|&b| legacy::cp1252(b)).collect::<String>().replace("\r\n", "\n").replace('\r', "\n").replace('\u{C}', "\n");
    Ok(doc_from_text(&t))
}
/// UOF: UOF 1.0 is one XML file (paragraphs 段落 with text strings 文本串), UOF 2.0 is an OpenDocument-like package.
pub fn read_uof(d: &[u8]) -> Result<Doc, String> {
    if d.starts_with(b"PK") { return if zipio::read(d, "content.xml")?.is_some() { formats::read_odf(d) } else { Err("UOF: unknown package layout".into()) }; }
    let s = String::from_utf8_lossy(d); if !s.contains("UOF") && !s.contains("uof") { return Err("UOF: not a UOF document".into()); }
    let p = formats::xml_paras(&s, "段落", "文本串"); if p.iter().all(|x| x.text().is_empty()) && p.len() <= 1 { return Err("UOF: no text found".into()); }
    Ok(Doc { paras: p, ..Default::default() })
}
/// .wps: only the variant that is a Word 97 compatible compound file is read.
pub fn read_wps(d: &[u8]) -> Result<Doc, String> {
    match Cfb::open(d) { Ok(c) if c.stream("WordDocument").is_some() => legacy::read_doc(d), Ok(_) => Err("WPS: only Word-compatible .wps files can be opened (Works and old Kingsoft formats are not supported)".into()), Err(e) => Err(format!("WPS: {e}")) }
}
// ---- Pages ----
fn varint(d: &[u8], i: &mut usize) -> Option<u64> { let (mut v, mut s) = (0u64, 0); loop { let b = *d.get(*i)?; *i += 1; v |= ((b & 0x7F) as u64).checked_shl(s)?; if b & 0x80 == 0 { return Some(v); } s += 7; if s > 63 { return None; } } }
/// Raw Snappy block decoder (the compression used inside .iwa files).
fn snappy(d: &[u8]) -> Option<Vec<u8>> {
    let mut i = 0; let n = varint(d, &mut i)? as usize; if n > 64 << 20 { return None; } let mut out: Vec<u8> = Vec::with_capacity(n.min(1 << 20));
    while i < d.len() && out.len() < n {
        let tag = d[i]; i += 1;
        match tag & 3 {
            0 => { let mut l = (tag >> 2) as usize; if l >= 60 { let k = l - 59; let mut v = 0usize; for j in 0..k { v |= (*d.get(i + j)? as usize) << (8 * j); } i += k; l = v; } let l = l + 1; out.extend_from_slice(d.get(i..i + l)?); i += l; }
            t => { let (l, off) = match t { 1 => { let o = ((tag as usize >> 5) << 8) | *d.get(i)? as usize; i += 1; (4 + ((tag as usize >> 2) & 7), o) } 2 => { let o = r16(d, i); i += 2; (1 + (tag as usize >> 2), o) } _ => { let o = r32(d, i); i += 4; (1 + (tag as usize >> 2), o) } };
                if off == 0 || off > out.len() || out.len() + l > n { return None; } for _ in 0..l { let b = out[out.len() - off]; out.push(b); } }
        }
    }
    (out.len() == n).then_some(out)
}
/// Text of the StorageArchive messages (type 2001, field 3) found in the unpacked records of one .iwa file.
fn iwa_texts(d: &[u8]) -> Vec<String> {
    let mut data = vec![]; let mut i = 0;
    while i + 4 <= d.len() && d[i] == 0 { let l = r16(d, i + 1) | (d[i + 3] as usize) << 16; let Some(chunk) = d.get(i + 4..i + 4 + l) else { break }; match snappy(chunk) { Some(b) => data.extend(b), None => break } i += 4 + l; if data.len() > 256 << 20 { break; } }
    let (mut out, mut p) = (vec![], 0usize);
    while p < data.len() {
        let Some(al) = varint(&data, &mut p) else { break }; let Some(info) = data.get(p..p + al as usize) else { break }; p += al as usize;
        // ArchiveInfo: field 2 (repeated) = MessageInfo { 1: type, 3: length }
        let mut msgs: Vec<(u64, usize)> = vec![]; let mut q = 0;
        while q < info.len() { let Some(key) = varint(info, &mut q) else { break }; match key & 7 { 0 => { if varint(info, &mut q).is_none() { break; } } 2 => { let Some(l) = varint(info, &mut q) else { break }; let Some(m) = info.get(q..q + l as usize) else { break }; q += l as usize;
                if key >> 3 == 2 { let (mut ty, mut len, mut r) = (0u64, 0usize, 0); while r < m.len() { let Some(k) = varint(m, &mut r) else { break }; match k & 7 { 0 => { let Some(v) = varint(m, &mut r) else { break }; match k >> 3 { 1 => ty = v, 3 => len = v as usize, _ => {} } } 2 => { let Some(l) = varint(m, &mut r) else { break }; r += l as usize; } 1 => r += 8, 5 => r += 4, _ => break } } msgs.push((ty, len)); } }
            1 => q += 8, 5 => q += 4, _ => break } }
        for (ty, len) in msgs { let Some(body) = data.get(p..p + len) else { p = data.len(); break }; p += len;
            if ty == 2001 { let mut r = 0; while r < body.len() { let Some(k) = varint(body, &mut r) else { break }; match k & 7 { 0 => { if varint(body, &mut r).is_none() { break; } } 2 => { let Some(l) = varint(body, &mut r) else { break }; let Some(f) = body.get(r..r + l as usize) else { break }; r += l as usize; if k >> 3 == 3 { if let Ok(s) = std::str::from_utf8(f) { out.push(s.to_string()); } } } 1 => r += 8, 5 => r += 4, _ => break } } } }
        if out.len() > 100_000 { break; }
    }
    out
}
pub fn read_pages(d: &[u8]) -> Result<Doc, String> {
    if !d.starts_with(b"PK") { return Err("PAGES: not a Pages package".into()); }
    if let Some(x) = zipio::read(d, "index.xml")? { let p = formats::xml_paras(&String::from_utf8_lossy(&x), "p", ""); if p.iter().any(|x| !x.text().trim().is_empty()) { return Ok(Doc { paras: p, ..Default::default() }); } }
    for name in ["Index/Document.iwa", "Index/Document.iwa.bak"] { if let Some(iwa) = zipio::read(d, name)? { let t = iwa_texts(&iwa); if !t.is_empty() { return Ok(doc_from_text(&t.join("\n"))); } } }
    Err("PAGES: no text found (unsupported Pages version, or the document is empty)".into())
}
#[cfg(test)]
mod tests { use super::*;
    fn wri(text: &[u8]) -> Vec<u8> { let mut d = vec![0u8; 128]; d[0] = 0x31; d[1] = 0xBE; let end = (128 + text.len()) as u32; d[14..18].copy_from_slice(&end.to_le_bytes()); d.extend(text); d.extend([0u8; 40]); d }
    #[test] fn write_files() {
        let d = read_wri(&wri(b"First line\r\nSecond \x93quoted\x94 caf\xE9\r\x0CNext page")).unwrap(); let t: Vec<String> = d.paras.iter().map(|p| p.text()).collect(); assert_eq!(t, ["First line", "Second “quoted” café", "", "Next page"]);
        assert!(read_wri(b"nope").is_err()); assert!(read_wri(&[0x31, 0xBE]).is_err());
    }
    #[test] fn uof_and_wps() {
        let x = "<?xml version=\"1.0\"?><uof:UOFDocument xmlns:uof=\"u\" xmlns:字=\"z\"><字:段落><字:句><字:文本串>한글 문장</字:文本串></字:句></字:段落><字:段落><字:句><字:文本串>Second</字:文本串></字:句></字:段落></uof:UOFDocument>";
        let t: Vec<String> = read_uof(x.as_bytes()).unwrap().paras.iter().map(|p| p.text()).collect(); assert_eq!(t, ["한글 문장", "Second"]); assert!(read_uof(b"<html/>").is_err());
        assert!(read_wps(b"junk").is_err()); let works = omni_common::cfb::write(&[("CONTENTS", vec![1, 2, 3])]).unwrap(); assert!(read_wps(&works).unwrap_err().contains("Word-compatible"));
    }
    /// Snappy "literal only" encoder, enough to build a test .iwa
    fn snappy_lit(d: &[u8]) -> Vec<u8> { let mut o = vec![]; let mut n = d.len(); loop { let b = (n & 0x7F) as u8; n >>= 7; if n == 0 { o.push(b); break; } o.push(b | 0x80); } for c in d.chunks(60) { o.push(((c.len() - 1) << 2) as u8); o.extend(c); } o }
    fn pb_varint(mut v: u64) -> Vec<u8> { let mut o = vec![]; loop { let b = (v & 0x7F) as u8; v >>= 7; if v == 0 { o.push(b); return o; } o.push(b | 0x80); } }
    fn pb_len(field: u64, body: &[u8]) -> Vec<u8> { let mut o = pb_varint(field << 3 | 2); o.extend(pb_varint(body.len() as u64)); o.extend(body); o }
    #[test] fn pages_xml_and_iwa() {
        let mut z = zipio::Writer::new(); z.add("index.xml", "<?xml version=\"1.0\"?><sf:document xmlns:sf=\"s\"><sf:text-body><sf:p>Old <sf:span>Pages</sf:span> text</sf:p><sf:p>Line two</sf:p></sf:text-body></sf:document>".as_bytes());
        let t: Vec<String> = read_pages(&z.finish()).unwrap().paras.iter().map(|p| p.text()).collect(); assert_eq!(t, ["Old Pages text", "Line two"]);
        let storage = [pb_len(3, "Hello from IWA\nSecond paragraph".as_bytes()), pb_len(3, "Header text".as_bytes())].concat();
        let info = [pb_varint(1 << 3), pb_varint(7), pb_len(2, &[pb_varint(1 << 3), pb_varint(2001), pb_varint(3 << 3), pb_varint(storage.len() as u64)].concat())].concat();
        let rec = [pb_varint(info.len() as u64), info, storage].concat(); let c = snappy_lit(&rec); let mut iwa = vec![0u8, (c.len() & 255) as u8, (c.len() >> 8) as u8, 0]; iwa.extend(c);
        let mut z = zipio::Writer::new(); z.add("Index/Document.iwa", &iwa); let t: Vec<String> = read_pages(&z.finish()).unwrap().paras.iter().map(|p| p.text()).collect(); assert_eq!(t, ["Hello from IWA", "Second paragraph", "Header text"]);
        assert!(read_pages(b"junk").is_err());
    }
    #[test] fn snappy_copies() { // "abcabcabc" = literal "abc" + copy(len 6, offset 3)
        assert_eq!(snappy(&[9, 0x08, b'a', b'b', b'c', (6 - 1) << 2 | 2, 3, 0]).unwrap(), b"abcabcabc"); assert!(snappy(&[5, 0x00, b'a', 0x01, 9, 1]).is_none());
    }
    #[test] fn robust() {
        use std::time::Duration; let w = wri(b"Hello\r\nWorld"); omni_common::fuzz::check(&w, 202648, 2000, Duration::from_secs(2), |d| { let _ = read_wri(d); }).unwrap();
        let x = b"<uof:UOFDocument><x:\xE6\xAE\xB5\xE8\x90\xBD>t</x:\xE6\xAE\xB5\xE8\x90\xBD></uof:UOFDocument>".to_vec(); omni_common::fuzz::check(&x, 1, 2000, Duration::from_secs(2), |d| { let _ = read_uof(d); }).unwrap();
        let mut z = zipio::Writer::new(); z.add("Index/Document.iwa", &[0, 5, 0, 0, 5, 0, 0x04, b'a', b'b']); let p = z.finish(); omni_common::fuzz::check(&p, 2, 3000, Duration::from_secs(2), |d| { let _ = read_pages(d); }).unwrap();
    }
}
