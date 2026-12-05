// SPDX-License-Identifier: GPL-3.0-only
//! PowerPoint 97-2003 presentations (.ppt, .pps, .pot: binary records in an OLE2 compound file). Read only.
//! Imported: slide order, titles, body text (one bullet per paragraph), text boxes and speaker notes.
//! Not imported: pictures, shapes without text, formatting, animations, masters and themes (the deck uses OmniShow's default theme).
use crate::{Deck, Slide};
use omni_common::cfb::Cfb;
use std::collections::{HashMap, HashSet};

fn r16(d: &[u8], o: usize) -> u16 { d.get(o..o + 2).map_or(0, |x| u16::from_le_bytes([x[0], x[1]])) }
fn r32(d: &[u8], o: usize) -> u32 { d.get(o..o + 4).map_or(0, |x| u32::from_le_bytes([x[0], x[1], x[2], x[3]])) }
/// One record: (version, instance, type, body, offset of the next record).
fn rec(d: &[u8], o: usize) -> Option<(u8, u16, u16, &[u8], usize)> {
    let h = d.get(o..o.checked_add(8)?)?; let (vi, ty, len) = (u16::from_le_bytes([h[0], h[1]]), u16::from_le_bytes([h[2], h[3]]), u32::from_le_bytes([h[4], h[5], h[6], h[7]]) as usize);
    let end = o.checked_add(8)?.checked_add(len)?; let body = d.get(o + 8..end)?; Some(((vi & 0xF) as u8, vi >> 4, ty, body, end))
}
fn children(body: &[u8]) -> Vec<(u8, u16, u16, &[u8])> { let (mut v, mut o) = (vec![], 0); while let Some((ver, inst, ty, b, next)) = rec(body, o) { v.push((ver, inst, ty, b)); o = next; if v.len() > 200_000 { break; } } v }
fn latin(b: &[u8]) -> String { b.iter().map(|&c| match c { 0x80 => '€', 0x85 => '…', 0x91 => '‘', 0x92 => '’', 0x93 => '“', 0x94 => '”', 0x95 => '•', 0x96 => '–', 0x97 => '—', c => c as char }).collect() }
/// Text atoms in document order below `body`: (text type if a TextHeaderAtom came first, text).
fn texts(body: &[u8], out: &mut Vec<(Option<u32>, String)>, depth: u32) {
    if depth > 24 || out.len() > 100_000 { return; } let mut kind = None;
    for (ver, _, ty, b) in children(body) {
        match ty {
            0x0F9F => kind = Some(r32(b, 0)),
            0x0FA0 | 0x0FA8 => { let b = &b[..b.len().min(1 << 20)]; let s = if ty == 0x0FA0 { char::decode_utf16(b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]]))).map(|r| r.unwrap_or('\u{FFFD}')).collect() } else { latin(b) }; out.push((kind.take(), s)); }
            _ if ver == 0xF => texts(b, out, depth + 1),
            _ => {}
        }
    }
}
fn paragraphs(s: &str) -> Vec<String> { s.split(['\r', '\n', '\u{B}']).map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect() }
/// persistId -> stream offset, from the newest edit back to the oldest.
fn persist_dir(ppt: &[u8], cur: &[u8]) -> Option<(HashMap<u32, usize>, u32)> {
    let (_, _, ty, body, _) = rec(cur, 0)?; if ty != 0x0FF6 || r32(body, 4) != 0xE391_C05F { return None; }
    let (mut at, mut map, mut doc, mut seen) = (r32(body, 8) as usize, HashMap::new(), None, HashSet::new());
    while seen.insert(at) && seen.len() < 256 {
        let (_, _, ty, ue, _) = rec(ppt, at)?; if ty != 0x0FF5 { return None; }
        doc.get_or_insert(r32(ue, 16)); let (prev, dir) = (r32(ue, 8) as usize, r32(ue, 12) as usize);
        let (_, _, ty, pd, _) = rec(ppt, dir)?; if ty != 0x1772 { return None; }
        let mut o = 0; while o + 4 <= pd.len() { let head = r32(pd, o); let (id, n) = (head & 0xF_FFFF, (head >> 20) as usize); o += 4; for k in 0..n { if o + 4 > pd.len() { break; } map.entry(id + k as u32).or_insert(r32(pd, o) as usize); o += 4; } }
        if prev == 0 { break; } at = prev;
    }
    Some((map, doc?))
}
/// Slide texts that live in SlideListWithText (titles and body placeholders): per slide (persistId, [(type, text)]).
fn slide_list(doc_body: &[u8]) -> Vec<(u32, Vec<(Option<u32>, String)>)> {
    let mut out = vec![];
    for (_, inst, ty, b) in children(doc_body) { if ty != 0x0FF0 || inst != 0 { continue; }
        let mut cur: Option<(u32, Vec<(Option<u32>, String)>)> = None; let mut kind = None;
        for (_, _, t, x) in children(b) { match t {
            0x03F3 => { if let Some(c) = cur.take() { out.push(c); } cur = Some((r32(x, 0), vec![])); kind = None; }
            0x0F9F => kind = Some(r32(x, 0)),
            0x0FA0 | 0x0FA8 => { let s = if t == 0x0FA0 { char::decode_utf16(x.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]]))).map(|r| r.unwrap_or('\u{FFFD}')).collect() } else { latin(x) }; if let Some(c) = cur.as_mut() { c.1.push((kind.take(), s)); } }
            _ => {} } }
        if let Some(c) = cur.take() { out.push(c); } }
    out
}
fn build_slide(listed: &[(Option<u32>, String)], boxes: &[(Option<u32>, String)], notes: &[(Option<u32>, String)]) -> Slide {
    let (mut title, mut bullets, mut seen) = (String::new(), vec![], HashSet::new());
    for (k, t) in listed { for p in paragraphs(t) { seen.insert(p.clone()); if matches!(k, Some(0) | Some(6)) && title.is_empty() { title = p; } else { bullets.push(p); } } }
    for (_, t) in boxes { for p in paragraphs(t) { if seen.insert(p.clone()) { if title.is_empty() { title = p; } else { bullets.push(p); } } } }
    Slide { title, bullets, notes: notes.iter().flat_map(|(_, t)| paragraphs(t)).collect::<Vec<_>>().join("\n"), ..Default::default() }
}
/// Opens a .ppt file.
pub fn read(d: &[u8]) -> Result<Deck, String> {
    let c = Cfb::open(d).map_err(|e| format!("PPT: {e}"))?; let ppt = c.stream("PowerPoint Document").ok_or("PPT: no PowerPoint Document stream")?;
    let mut slides: Vec<Slide> = vec![];
    if let Some((map, doc_id)) = c.stream("Current User").and_then(|cu| persist_dir(&ppt, &cu)) {
        let at = |id: u32| map.get(&id).and_then(|o| rec(&ppt, *o));
        if let Some((_, _, 0x03E8, doc, _)) = at(doc_id) { for (id, listed) in slide_list(doc).into_iter().take(10_000) {
            let (mut boxes, mut notes) = (vec![], vec![]);
            if let Some((_, _, 0x03EE, sb, _)) = at(id) {
                texts(sb, &mut boxes, 0);
                if let Some((_, _, _, a)) = children(sb).into_iter().find(|x| x.2 == 0x03EF) { if let Some((_, _, 0x03F0, nb, _)) = at(r32(a, 16)) { texts(nb, &mut notes, 0); } }
            }
            slides.push(build_slide(&listed, &boxes, &notes)); } }
    }
    if slides.is_empty() { // damaged persist directory: take the outline text wherever it is
        fn find(b: &[u8], depth: u32, out: &mut Vec<Slide>) { if depth > 16 { return; } for (ver, inst, ty, x) in children(b) { if ty == 0x0FF0 && inst == 0 { for (_, l) in slide_list_from(x) { out.push(build_slide(&l, &[], &[])); } } else if ver == 0xF { find(x, depth + 1, out); } } }
        fn slide_list_from(list: &[u8]) -> Vec<(u32, Vec<(Option<u32>, String)>)> { let mut wrap = vec![]; wrap.extend(((0xFu16) | 0).to_le_bytes()); wrap.extend(0x0FF0u16.to_le_bytes()); wrap.extend((list.len() as u32).to_le_bytes()); wrap.extend(list); slide_list(&wrap) }
        find(&ppt, 0, &mut slides);
    }
    if slides.is_empty() { return Err("PPT: no slides found".into()); }
    Ok(Deck { slides, ..Deck::default() })
}
#[cfg(test)]
mod tests { use super::*;
    fn r(ver: u8, inst: u16, ty: u16, body: &[u8]) -> Vec<u8> { let mut v = (((inst << 4) | ver as u16)).to_le_bytes().to_vec(); v.extend(ty.to_le_bytes()); v.extend((body.len() as u32).to_le_bytes()); v.extend(body); v }
    fn u16s(s: &str) -> Vec<u8> { s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect() }
    fn persist(id: u32) -> Vec<u8> { let mut b = id.to_le_bytes().to_vec(); b.extend([0u8; 16]); r(0, 0, 0x03F3, &b) }
    /// Two slides: placeholders in SlideListWithText, one extra text box and a notes page for slide 1.
    fn sample() -> Vec<u8> {
        let slwt = [persist(2), r(0, 0, 0x0F9F, &0u32.to_le_bytes()), r(0, 0, 0x0FA0, &u16s("Quarterly 보고")), r(0, 0, 0x0F9F, &1u32.to_le_bytes()), r(0, 0, 0x0FA8, b"first point\rsecond \x93quoted\x94"), persist(3), r(0, 0, 0x0F9F, &6u32.to_le_bytes()), r(0, 0, 0x0FA0, &u16s("Second"))].concat();
        let doc = r(0xF, 0, 0x03E8, &r(0xF, 0, 0x0FF0, &slwt));
        let slide_atom = { let mut a = vec![0u8; 12]; a.extend(0u32.to_le_bytes()); a.extend(4u32.to_le_bytes()); a.extend([0u8; 4]); r(2, 0, 0x03EF, &a) };
        let tb = r(0xF, 0, 0xF00D, &r(0, 0, 0x0FA0, &u16s("Loose text box")));
        let slide1 = r(0xF, 0, 0x03EE, &[slide_atom.clone(), r(0xF, 0, 0x040C, &tb)].concat());
        let slide2 = r(0xF, 0, 0x03EE, &{ let mut a = vec![0u8; 20]; a[16] = 0; r(2, 0, 0x03EF, &a) });
        let notes = r(0xF, 0, 0x03F0, &r(0xF, 0, 0x040C, &r(0xF, 0, 0xF00D, &r(0, 0, 0x0FA0, &u16s("Say hello\rthen go on")))));
        let mut stream = vec![]; let mut off = |s: &mut Vec<u8>, rec: &[u8]| { let o = s.len(); s.extend(rec); o as u32 };
        let (o_doc, o_s1, o_s2, o_n) = (off(&mut stream, &doc), off(&mut stream, &slide1), off(&mut stream, &slide2), off(&mut stream, &notes));
        let mut pd = vec![]; for (id, o) in [(1u32, o_doc), (2, o_s1), (3, o_s2), (4, o_n)] { pd.extend(((id & 0xFFFFF) | (1 << 20)).to_le_bytes()); pd.extend(o.to_le_bytes()); }
        let o_pd = off(&mut stream, &r(0, 0, 0x1772, &pd));
        let mut ue = vec![0u8; 28]; ue[8..12].copy_from_slice(&0u32.to_le_bytes()); ue[12..16].copy_from_slice(&o_pd.to_le_bytes()); ue[16..20].copy_from_slice(&1u32.to_le_bytes());
        let o_ue = off(&mut stream, &r(0, 0, 0x0FF5, &ue));
        let mut cu = vec![0u8; 20]; cu[4..8].copy_from_slice(&0xE391_C05Fu32.to_le_bytes()); cu[8..12].copy_from_slice(&o_ue.to_le_bytes());
        omni_common::cfb::write(&[("PowerPoint Document", stream), ("Current User", r(0, 0, 0x0FF6, &cu))]).unwrap()
    }
    #[test] fn reads_titles_bullets_boxes_and_notes() {
        let d = read(&sample()).unwrap(); assert_eq!(d.slides.len(), 2);
        let s = &d.slides[0]; assert_eq!(s.title, "Quarterly 보고"); assert_eq!(s.bullets, ["first point", "second “quoted”", "Loose text box"]); assert_eq!(s.notes, "Say hello\nthen go on");
        assert_eq!((d.slides[1].title.as_str(), d.slides[1].bullets.len()), ("Second", 0));
    }
    #[test] fn damaged_directory_falls_back_to_outline_text() {
        let mut b = sample(); let c = Cfb::open(&b).unwrap(); let mut cu = c.stream("Current User").unwrap(); cu[12] ^= 0xFF; // wrong header token
        let ppt = c.stream("PowerPoint Document").unwrap(); b = omni_common::cfb::write(&[("PowerPoint Document", ppt), ("Current User", cu)]).unwrap();
        let d = read(&b).unwrap(); assert_eq!(d.slides.len(), 2); assert_eq!(d.slides[0].title, "Quarterly 보고");
    }
    #[test] fn robust() {
        use std::time::Duration; let b = sample();
        omni_common::fuzz::check(&b, 202648, 4000, Duration::from_secs(3), |d| { let _ = read(d); }).unwrap();
        for d in [&b""[..], b"x", &[0u8; 700][..]] { assert!(read(d).is_err()); }
    }
}
