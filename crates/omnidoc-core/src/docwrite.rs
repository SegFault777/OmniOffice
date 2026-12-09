// SPDX-License-Identifier: GPL-3.0-only
//! Word 97-2003 (.doc) writer.
//!
//! Layout of the produced file (an OLE2 compound file, see `omni_common::cfb::write`):
//! * `WordDocument` stream: FIB, the text as one UTF-16 piece, the CHPX/PAPX formatting pages (FKP) and the section properties.
//! * `1Table` stream: stylesheet (only "Normal"), font table, section table, header/footer table, bin tables, field table,
//!   document properties and the piece table (CLX).
//! * `\x05SummaryInformation` stream (only if a title, subject, author or keywords is set).
//!
//! What is saved: text, paragraph alignment / spacing before and after / line spacing / page break before, bold, italic,
//! underline, strike-through, size, colour, super/subscript, highlight, font family, character spacing, headers and footers
//! (with a page number field), page size and margins, document properties. Headings are saved as direct formatting
//! (bold + size + outline level), not as named styles. Tables are saved as tab separated lines, hyperlinks as blue
//! underlined text, pictures are dropped: `warnings` lists what a given document loses.
use crate::model::*;
use omni_common::cfb;
use std::collections::HashMap;

const FC_MIN: usize = 0x400; // where the text starts in the WordDocument stream
const FIB_END: usize = 0x384;

fn w16(v: &mut Vec<u8>, x: u16) { v.extend_from_slice(&x.to_le_bytes()); }
fn w32(v: &mut Vec<u8>, x: u32) { v.extend_from_slice(&x.to_le_bytes()); }
fn put16(b: &mut [u8], o: usize, x: u16) { b[o..o + 2].copy_from_slice(&x.to_le_bytes()); }
fn put32(b: &mut [u8], o: usize, x: u32) { b[o..o + 4].copy_from_slice(&x.to_le_bytes()); }

/// What the DOC writer cannot keep for this document (shown to the user after saving).
pub fn warnings(d: &Doc) -> Vec<String> {
    let mut w = vec![];
    if d.paras.iter().any(|p| p.image.is_some()) { w.push("pictures are not saved in .doc".into()); }
    if d.paras.iter().any(|p| p.table) { w.push("tables are saved as tab separated lines in .doc".into()); }
    if d.paras.iter().any(|p| p.runs.iter().any(|r| r.link.is_some())) { w.push("hyperlinks are saved as blue underlined text in .doc".into()); }
    w
}

// ---------- sprm helpers ----------
/// Collects sprms (opcode + operand) and emits them sorted by opcode.
#[derive(Default)]
struct Sprms(Vec<(u16, Vec<u8>)>);
impl Sprms {
    fn b(&mut self, op: u16, v: u8) { self.0.push((op, vec![v])); }
    fn h(&mut self, op: u16, v: u16) { self.0.push((op, v.to_le_bytes().to_vec())); }
    fn l(&mut self, op: u16, v: u32) { self.0.push((op, v.to_le_bytes().to_vec())); }
    fn bytes(mut self) -> Vec<u8> { self.0.sort_by_key(|x| x.0); let mut o = vec![]; for (op, d) in self.0 { w16(&mut o, op); o.extend(d); } o }
}

/// Nearest of Word's 16 highlight colours (ico values 1..16).
fn ico(rgb: u32) -> u8 {
    const T: [(u8, u32); 16] = [(1, 0x000000), (2, 0x0000FF), (3, 0x00FFFF), (4, 0x00FF00), (5, 0xFF00FF), (6, 0xFF0000), (7, 0xFFFF00), (8, 0xFFFFFF),
        (9, 0x000080), (10, 0x008080), (11, 0x008000), (12, 0x800080), (13, 0x800000), (14, 0x808000), (15, 0x808080), (16, 0xC0C0C0)];
    let d = |a: u32, b: u32| { let f = |s: u32| ((a >> s) as i32 & 255) - ((b >> s) as i32 & 255); f(16).pow(2) + f(8).pow(2) + f(0).pow(2) };
    T.iter().min_by_key(|(_, c)| d(rgb, *c)).map_or(7, |x| x.0)
}

/// Font table: Calibri (Latin default), Malgun Gothic (Far East default), Consolas (code) and every font used by a run.
struct Fonts(Vec<String>);
impl Fonts {
    fn new(d: &Doc) -> Fonts {
        let mut v: Vec<String> = ["Calibri", "Malgun Gothic", "Consolas"].iter().map(|s| s.to_string()).collect();
        for p in &d.paras { for r in &p.runs { if let Some(f) = r.font.as_deref().map(str::trim).filter(|f| !f.is_empty()) { if !v.iter().any(|x| x == f) { v.push(f.to_string()); } } } }
        v.truncate(60); Fonts(v)
    }
    fn idx(&self, n: &str) -> Option<u16> { self.0.iter().position(|x| x == n).map(|i| i as u16) }
    fn sttb(&self) -> Vec<u8> {
        let mut o = vec![]; w16(&mut o, self.0.len() as u16); w16(&mut o, 0);
        for n in &self.0 {
            let units: Vec<u16> = n.encode_utf16().take(30).collect(); let mono = n == "Consolas" || n.contains("Mono") || n.contains("Courier");
            let mut e = vec![if mono { 0x35u8 } else { 0x26 }]; // pitch, TrueType, family (modern / swiss)
            w16(&mut e, 400); e.push(if n == "Malgun Gothic" { 0x81 } else { 0 }); e.push(0); e.extend([0u8; 10 + 24]);
            for u in units { w16(&mut e, u); } w16(&mut e, 0);
            o.push(e.len() as u8); o.extend(e);
        }
        o
    }
}

fn base_size(s: Style) -> Option<u16> { match s { Style::Title => Some(56), Style::H1 => Some(40), Style::H2 => Some(32), Style::H3 => Some(26), Style::Code => Some(20), _ => None } }

fn chpx(r: &Run, p: &Para, fonts: &Fonts) -> Vec<u8> {
    let mut s = Sprms::default();
    if r.bold || matches!(p.style, Style::Title | Style::H1 | Style::H2 | Style::H3) { s.b(0x0835, 1); }
    if r.italic || p.style == Style::Quote { s.b(0x0836, 1); }
    if r.strike { s.b(0x0837, 1); }
    if r.underline || (r.link.is_some() && r.color.is_none()) { s.b(0x2A3E, 1); }
    if let Some(h) = r.highlight { s.b(0x2A0C, ico(h)); }
    if r.script == 1 || r.script == 2 { s.b(0x2A48, r.script); }
    if let Some(hps) = r.size.map(|v| v as u16 * 2).or(base_size(p.style)) { s.h(0x4A43, hps.clamp(2, 3276)); }
    let font = r.font.as_deref().map(str::trim).filter(|f| !f.is_empty()).and_then(|f| fonts.idx(f)).or(if p.style == Style::Code { Some(2) } else { None });
    if let Some(f) = font { s.h(0x4A4F, f); s.h(0x4A50, f); s.h(0x4A51, f); }
    if let Some(c) = r.color.or(r.link.as_ref().map(|_| 0x0563C1)) { s.l(0x6870, (c >> 16 & 255) | (c & 0xFF00) | (c & 255) << 16); } // COLORREF = 0x00BBGGRR
    if let Some(sp) = r.spacing { s.h(0x8840, (sp as i16 * 10) as u16); }
    s.bytes()
}

fn papx(p: &Para) -> Vec<u8> {
    let mut s = Sprms::default();
    let heading = match p.style { Style::H1 => Some(0u8), Style::H2 => Some(1), Style::H3 => Some(2), _ => None };
    if let Some(l) = heading { s.b(0x2640, l); s.b(0x2406, 1); } // outline level, keep with next
    if p.style == Style::Title { s.b(0x2406, 1); }
    match p.align { Align::Center => s.b(0x2461, 1), Align::Right => s.b(0x2461, 2), Align::Justify => s.b(0x2461, 3), Align::Left => {} }
    if p.page_break { s.b(0x2407, 1); }
    if let Some(v) = p.before { s.h(0xA413, (v as u32 * 20).min(31680) as u16); }
    if let Some(v) = p.after { s.h(0xA414, (v as u32 * 20).min(31680) as u16); }
    if let Some(pct) = p.spacing { let v = (pct as u32 * 240 / 100).clamp(20, 31680) as u16; s.0.push((0x6412, vec![v as u8, (v >> 8) as u8, 1, 0])); } // dyaLine + fMultLinespace
    let left = p.left as u32 * 20 + if p.style == Style::Quote { 720 } else { 0 }; if left > 0 { s.h(0x840F, left.min(31680) as u16); }
    if p.first != 0 { s.h(0x8411, (p.first as i32 * 20) as i16 as u16); } // sprmPDxaLeft1 = first line relative to the left indent
    s.bytes()
}

// ---------- formatting pages (FKP) ----------
struct Ent { s: u32, e: u32, data: Vec<u8> }

/// The record stored for one formatting entry: PAPX = [cb][istd + sprms, padded to odd length], CHPX = [len][sprms].
fn record(e: &Ent, papx: bool) -> Vec<u8> {
    let body: Vec<u8> = if papx { let mut b = vec![0u8, 0]; b.extend(&e.data); if b.len() % 2 == 0 { b.push(0); } b } else { e.data.clone() };
    let mut r = vec![if papx { body.len().div_ceil(2) as u8 } else { body.len() as u8 }]; r.extend(body); r
}

/// Packs `ents` (contiguous file-offset ranges) into 512-byte pages appended to `out` (which must be 512-aligned; the page number of a page
/// is its offset / 512). Returns (first fc, page number) per page. Page layout: rgfc[n+1] (u32), then n BX entries (CHPX: 1 byte,
/// PAPX: 13 bytes = offset/2 + 12 zero bytes), the records grow down from the end, the last byte is the number of runs.
fn fkps(ents: &[Ent], papx: bool, out: &mut Vec<u8>) -> Vec<(u32, u32)> {
    let (bx, max_runs) = if papx { (13usize, 29usize) } else { (1, 255) };
    let mut pages = vec![]; let mut i = 0;
    while i < ents.len() {
        let mut page = vec![0u8; 512]; let mut top = 511usize; let mut seen: HashMap<&[u8], usize> = HashMap::new(); let mut offs: Vec<usize> = vec![];
        while i + offs.len() < ents.len() && offs.len() < max_runs {
            let n = offs.len(); let e = &ents[i + n];
            let rec = if e.data.is_empty() || seen.contains_key(e.data.as_slice()) { None } else { Some(record(e, papx)) };
            let need = rec.as_ref().map_or(0, |r| r.len() + (r.len() & 1));
            if n > 0 && (n + 2) * 4 + (n + 1) * bx + need > top { break; }
            let ofs = match rec { None => seen.get(e.data.as_slice()).copied().unwrap_or(0), Some(r) => {
                top = (top - r.len()) & !1; page[top..top + r.len()].copy_from_slice(&r); seen.insert(e.data.as_slice(), top); top } };
            offs.push(ofs);
        }
        let n = offs.len();
        for k in 0..n { put32(&mut page, k * 4, ents[i + k].s); }
        put32(&mut page, n * 4, ents[i + n - 1].e);
        for (k, o) in offs.iter().enumerate() { page[(n + 1) * 4 + k * bx] = (*o / 2) as u8; }
        page[511] = n as u8; pages.push((ents[i].s, (out.len() / 512) as u32)); out.extend(page); i += n;
    }
    pages
}

// ---------- stylesheet ----------
fn stsh(fonts: &Fonts) -> Vec<u8> {
    let _ = fonts;
    let mut o = vec![]; w16(&mut o, 18); // cbStshi
    for v in [15u16, 10, 1, 0, 15, 0, 0, 1, 0] { w16(&mut o, v); } // cstd, cbSTDBaseInFile, flags, stiMax, istdMaxFixed, nVer, ftcAsci, ftcFE, ftcOther
    let mut std = vec![]; for v in [0u16, 0xFFF1, 0x0002, 26, 0] { w16(&mut std, v); } // StdfBase: sti 0 (Normal), paragraph style, no base, next = Normal, 2 upx
    let name: Vec<u16> = "Normal".encode_utf16().collect(); w16(&mut std, name.len() as u16); for u in &name { w16(&mut std, *u); } w16(&mut std, 0);
    w16(&mut std, 2); w16(&mut std, 0); // UpxPapx: istd only
    let mut c = Sprms::default(); c.h(0x4A4F, 0); c.h(0x4A50, 1); c.h(0x4A51, 0); c.h(0x4A43, 22); let c = c.bytes();
    w16(&mut std, c.len() as u16); std.extend(&c); if std.len() % 2 == 1 { std.push(0); }
    w16(&mut o, std.len() as u16); o.extend(std);
    for _ in 1..15 { w16(&mut o, 0); } // unused fixed slots
    o
}

// ---------- document properties ----------
fn summary_info(p: &Props) -> Option<Vec<u8>> {
    let items: Vec<(u32, &str)> = [(2u32, p.title.as_str()), (3, p.subject.as_str()), (4, p.author.as_str()), (5, p.keywords.as_str())].into_iter().filter(|x| !x.1.is_empty()).collect();
    if items.is_empty() { return None; }
    let mut vals: Vec<Vec<u8>> = vec![{ let mut v = vec![]; w32(&mut v, 2); w32(&mut v, 1200); v }]; // codepage property (VT_I2)
    for (_, s) in &items { let u: Vec<u16> = s.encode_utf16().chain(std::iter::once(0)).collect(); let mut v = vec![]; w32(&mut v, 0x1F); w32(&mut v, u.len() as u32); for x in &u { w16(&mut v, *x); } while v.len() % 4 != 0 { v.push(0); } vals.push(v); }
    let n = vals.len(); let mut sec = vec![]; w32(&mut sec, 0); w32(&mut sec, n as u32);
    let mut off = 8 + n * 8; let ids: Vec<u32> = std::iter::once(1).chain(items.iter().map(|x| x.0)).collect();
    for (k, v) in vals.iter().enumerate() { w32(&mut sec, ids[k]); w32(&mut sec, off as u32); off += v.len(); }
    for v in &vals { sec.extend(v); } let l = sec.len() as u32; put32(&mut sec, 0, l);
    let mut o = vec![]; w16(&mut o, 0xFFFE); w16(&mut o, 0); w32(&mut o, 0x0002_0006); o.extend([0u8; 16]); w32(&mut o, 1);
    o.extend([0xE0, 0x85, 0x9F, 0xF2, 0xF9, 0x4F, 0x68, 0x10, 0xAB, 0x91, 0x08, 0x00, 0x2B, 0x27, 0xB3, 0xD9]); w32(&mut o, 48); o.extend(sec); Some(o)
}

fn clean(t: &str) -> String { t.chars().filter(|c| *c != '\r').map(|c| match c { '\n' => '\u{b}', c if c < ' ' && c != '\t' && c != '\u{b}' => ' ', c => c }).collect() }

/// UTF-16 units of a header/footer text; `{page}` and `{pages}` become PAGE / NUMPAGES fields. Returns the units; the field marks (cp of 0x13, 0x14, 0x15 and the field type) are added to `fields`, relative to the story.
fn hf_units(t: &str, fields: &mut Vec<(u32, u32, u32, u8)>, base: u32) -> Vec<u16> {
    let mut u: Vec<u16> = vec![];
    for part in hf_parts(&clean(t)) { match part {
        HfPart::Text(s) => u.extend(s.encode_utf16()),
        HfPart::Page | HfPart::Pages => { let (name, flt) = if part == HfPart::Page { (" PAGE ", 33u8) } else { (" NUMPAGES ", 26u8) };
            let b = base + u.len() as u32; u.push(0x13); u.extend(name.encode_utf16()); let s = base + u.len() as u32; u.push(0x14); u.push('1' as u16); let e = base + u.len() as u32; u.push(0x15); fields.push((b, s, e, flt)); } } }
    u.push(13); u
}

pub fn write_doc(d: &Doc) -> Result<Vec<u8>, String> {
    let fonts = Fonts::new(d);
    let empty = Para::default(); let paras: Vec<&Para> = if d.paras.is_empty() { vec![&empty] } else { d.paras.iter().collect() };
    // ---- text, with the character / paragraph runs in character positions ----
    let mut text: Vec<u16> = vec![]; let mut cruns: Vec<(u32, u32, Vec<u8>)> = vec![]; let mut pruns: Vec<(u32, u32, Vec<u8>)> = vec![];
    for p in &paras {
        let ps = text.len() as u32; let mut last = chpx(&Run::default(), p, &fonts);
        for r in &p.runs { let u: Vec<u16> = clean(&r.text).encode_utf16().collect(); if u.is_empty() { continue; }
            last = chpx(r, p, &fonts); let s = text.len() as u32; text.extend(&u); cruns.push((s, text.len() as u32, last.clone())); }
        let s = text.len() as u32; text.push(13); cruns.push((s, s + 1, last));
        pruns.push((ps, text.len() as u32, papx(p)));
    }
    let ccp_text = text.len() as u32;
    // ---- header and footer story (six separator stories, then even/odd/first header and footer of the one section) ----
    let (has_h, has_f) = (!d.header.is_empty(), !d.footer.is_empty());
    let mut fields = vec![]; let mut hdd_cps: Vec<u32> = vec![]; let mut hdd: Vec<u16> = vec![];
    if has_h || has_f {
        for k in 0..12 {
            hdd_cps.push(hdd.len() as u32);
            if k == 7 && has_h { let u = hf_units(&d.header, &mut fields, hdd.len() as u32); hdd.extend(u); }
            if k == 9 && has_f { let u = hf_units(&d.footer, &mut fields, hdd.len() as u32); hdd.extend(u); }
        }
        hdd.push(13); hdd_cps.push(hdd.len() as u32 - 1); // closing paragraph mark of the header document
    }
    let ccp_hdd = hdd.len() as u32;
    let total_cp = ccp_text + ccp_hdd; text.extend(&hdd);
    // ---- WordDocument stream ----
    let fc = |cp: u32| (FC_MIN as u32) + cp * 2; let fc_mac = fc(total_cp) as usize;
    let mut wd = vec![0u8; FC_MIN]; for u in &text { w16(&mut wd, *u); }
    wd.resize(wd.len().div_ceil(512) * 512, 0);
    let mut cents: Vec<Ent> = cruns.iter().map(|(s, e, d)| Ent { s: fc(*s), e: fc(*e), data: d.clone() }).collect();
    let mut pents: Vec<Ent> = pruns.iter().map(|(s, e, d)| Ent { s: fc(*s), e: fc(*e), data: { if d.is_empty() { vec![] } else { d.clone() } } }).collect();
    if ccp_hdd > 0 { cents.push(Ent { s: fc(ccp_text), e: fc(total_cp), data: vec![] });
        // one default paragraph per header/footer paragraph mark
        let mut s = ccp_text; for (k, u) in text[ccp_text as usize..].iter().enumerate() { if *u == 13 { pents.push(Ent { s: fc(s), e: fc(ccp_text + k as u32 + 1), data: vec![] }); s = ccp_text + k as u32 + 1; } }
        if s < total_cp { pents.push(Ent { s: fc(s), e: fc(total_cp), data: vec![] }); } }
    let cp_pages = fkps(&cents, false, &mut wd); let pp_pages = fkps(&pents, true, &mut wd);
    // section properties
    let tw = |mm: u16| ((mm as f64) * 1440. / 25.4).round() as u16; let (pw, ph, mg) = (tw(d.page.w_mm), tw(d.page.h_mm), tw(d.page.margin_mm));
    let mut sp = Sprms::default(); sp.h(0xB01F, pw); sp.h(0xB020, ph.max(1)); sp.h(0xB021, mg); sp.h(0xB022, mg); sp.h(0x9023, mg); sp.h(0x9024, mg); sp.h(0xB017, 720); sp.h(0xB018, 720);
    if pw > ph { sp.b(0x301D, 2); } let sp = sp.bytes();
    let sepx_off = wd.len() as u32; w16(&mut wd, sp.len() as u16); wd.extend(&sp);
    // ---- 1Table stream ----
    let mut t: Vec<u8> = vec![]; let mut fib: Vec<(usize, u32, u32)> = vec![]; // (pair index, fc, lcb)
    let mut add = |t: &mut Vec<u8>, idx: usize, data: Vec<u8>| { let o = t.len() as u32; fib.push((idx, o, data.len() as u32)); t.extend(&data); while t.len() % 4 != 0 { t.push(0); } };
    let st = stsh(&fonts); add(&mut t, 1, st.clone()); add(&mut t, 0, st);
    let mut sed = vec![]; w32(&mut sed, 0); w32(&mut sed, ccp_text); w16(&mut sed, 0xFFFF); w32(&mut sed, sepx_off); w16(&mut sed, 0xFFFF); w32(&mut sed, 0xFFFF_FFFF); add(&mut t, 6, sed);
    if ccp_hdd > 0 { let mut h = vec![]; for c in &hdd_cps { w32(&mut h, *c); } add(&mut t, 11, h);
        if !fields.is_empty() { let mut f = vec![]; for (b, s, e, _) in &fields { for c in [b, s, e] { w32(&mut f, *c); } } w32(&mut f, ccp_hdd); for (_, _, _, flt) in &fields { f.extend([0x13, *flt, 0x14, 0xFF, 0x15, 0x80]); } add(&mut t, 17, f); } }
    let bte = |pages: &[(u32, u32)], last: u32| { let mut b = vec![]; for p in pages { w32(&mut b, p.0); } w32(&mut b, last); for p in pages { w32(&mut b, p.1); } b };
    add(&mut t, 12, bte(&cp_pages, fc_mac as u32)); add(&mut t, 13, bte(&pp_pages, fc_mac as u32));
    add(&mut t, 15, fonts.sttb()); add(&mut t, 31, vec![0u8; 84]);
    let mut clx = vec![2u8]; w32(&mut clx, 16); w32(&mut clx, 0); w32(&mut clx, total_cp); w16(&mut clx, 0); w32(&mut clx, FC_MIN as u32); w16(&mut clx, 0); add(&mut t, 33, clx);
    // ---- FIB ----
    let mut f = vec![0u8; FIB_END]; put16(&mut f, 0, 0xA5EC); put16(&mut f, 2, 0x00C1); put16(&mut f, 6, 0x0409); put16(&mut f, 0x0A, 0x1200); put16(&mut f, 0x0C, 0x00BF);
    put16(&mut f, 0x14, 0x0100); put16(&mut f, 0x16, 0x0100); put32(&mut f, 0x18, FC_MIN as u32); put32(&mut f, 0x1C, fc_mac as u32);
    put16(&mut f, 0x20, 14); put16(&mut f, 0x3E, 22); put32(&mut f, 0x40, wd.len() as u32); put32(&mut f, 0x4C, ccp_text); put32(&mut f, 0x54, ccp_hdd); put16(&mut f, 0x98, 93);
    for (i, o, l) in fib { put32(&mut f, 0x9A + i * 8, o); put32(&mut f, 0x9A + i * 8 + 4, l); }
    wd[..FIB_END].copy_from_slice(&f);
    let mut streams: Vec<(&str, Vec<u8>)> = vec![("WordDocument", wd), ("1Table", t)];
    if let Some(s) = summary_info(&d.props) { streams.push(("\u{5}SummaryInformation", s)); }
    cfb::write(&streams)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn ico_picks_nearest() { assert_eq!(ico(0xFFFF00), 7); assert_eq!(ico(0x00FF10), 4); assert_eq!(ico(0x101010), 1); }
    #[test] fn empty_doc_is_valid() { let b = write_doc(&Doc::default()).unwrap(); assert_eq!(crate::legacy::read_doc(&b).unwrap().paras.len(), 1); }
}
