// SPDX-License-Identifier: GPL-3.0-only
//! PDF text extraction (read only). Finds the pages in reading order, decodes their content streams (Flate, ASCIIHex,
//! ASCII85) and collects the text shown by Tj/TJ/'/" using the fonts' ToUnicode maps. Layout, pictures and fonts are
//! not kept; scanned PDFs (pictures of text) have no text to extract; encrypted PDFs are rejected.
use crate::model::{Doc, Para};
use std::collections::{HashMap, HashSet};

const MAX_OBJECTS: usize = 400_000;
const MAX_PAGES: usize = 5_000;
const MAX_STREAM: usize = 64 << 20;
fn find(h: &[u8], n: &[u8], from: usize) -> Option<usize> { if n.is_empty() || from >= h.len() { return None; } h[from..].windows(n.len()).position(|w| w == n).map(|p| p + from) }
fn is_ws(b: u8) -> bool { matches!(b, b' ' | b'\t' | b'\r' | b'\n' | 0x0C | 0) }
fn is_delim(b: u8) -> bool { is_ws(b) || matches!(b, b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%') }

struct Obj { dict: Vec<u8>, stream: Option<Vec<u8>> }
/// Token after `key` in a dictionary text, e.g. key_val(d, "/Type") -> "/Page".
fn after<'a>(d: &'a [u8], key: &str) -> Option<&'a [u8]> {
    let k = key.as_bytes(); let mut from = 0;
    while let Some(p) = find(d, k, from) { let e = p + k.len(); if d.get(e).map_or(true, |b| is_delim(*b)) { let mut i = e; while d.get(i).map_or(false, |b| is_ws(*b)) { i += 1; } return d.get(i..); } from = e; }
    None
}
fn int_at(d: &[u8], i: usize) -> Option<(i64, usize)> { let mut j = i; while d.get(j).map_or(false, |b| is_ws(*b)) { j += 1; } let s = j; if d.get(j) == Some(&b'-') { j += 1; } while d.get(j).map_or(false, |b| b.is_ascii_digit()) { j += 1; } if j == s { return None; } std::str::from_utf8(&d[s..j]).ok()?.parse().ok().map(|v| (v, j)) }
/// "12 0 R" at `i`: (object number, index after R).
fn ref_at(d: &[u8], i: usize) -> Option<(u32, usize)> { let (n, j) = int_at(d, i)?; let (_, k) = int_at(d, j)?; let mut m = k; while d.get(m).map_or(false, |b| is_ws(*b)) { m += 1; } if d.get(m) == Some(&b'R') && d.get(m + 1).map_or(true, |b| is_delim(*b)) { Some((n as u32, m + 1)) } else { None } }
fn refs_of(d: &[u8], key: &str) -> Vec<u32> {
    let Some(v) = after(d, key) else { return vec![] }; let mut out = vec![];
    if v.first() == Some(&b'[') { let mut i = 1; while let Some((n, j)) = ref_at(v, i) { out.push(n); i = j; if out.len() > 100_000 { break; } } } else if let Some((n, _)) = ref_at(v, 0) { out.push(n); }
    out
}
fn name_of(d: &[u8], key: &str) -> Option<String> { let v = after(d, key)?; if v.first() != Some(&b'/') { return None; } let e = v[1..].iter().position(|b| is_delim(*b)).unwrap_or(v.len() - 1); Some(String::from_utf8_lossy(&v[1..1 + e]).into_owned()) }
fn int_of(d: &[u8], key: &str) -> Option<i64> { int_at(after(d, key)?, 0).map(|x| x.0) }

fn inflate(d: &[u8]) -> Option<Vec<u8>> { omni_common::zipio::inflate_raw(d.get(2..)?).ok().filter(|v| v.len() <= MAX_STREAM) }
fn a85(d: &[u8]) -> Vec<u8> {
    let (mut out, mut g, mut n) = (vec![], [0u32; 5], 0usize);
    for &b in d { match b { b'~' => break, b'z' if n == 0 => out.extend([0u8; 4]), b'!'..=b'u' => { g[n] = (b - b'!') as u32; n += 1; if n == 5 { let v = g.iter().fold(0u32, |a, x| a.wrapping_mul(85).wrapping_add(*x)); out.extend(v.to_be_bytes()); n = 0; } } _ => {} } }
    if n > 1 { for k in n..5 { g[k] = 84; } let v = g.iter().fold(0u32, |a, x| a.wrapping_mul(85).wrapping_add(*x)); out.extend(&v.to_be_bytes()[..n - 1]); } out
}
fn hex(d: &[u8]) -> Vec<u8> { let v: Vec<u8> = d.iter().take_while(|b| **b != b'>').filter_map(|b| (*b as char).to_digit(16).map(|x| x as u8)).collect(); v.chunks(2).map(|c| c[0] << 4 | c.get(1).copied().unwrap_or(0)).collect() }
/// Applies the /Filter chain of `dict` to the raw stream bytes; None when a filter is not supported.
fn decode(dict: &[u8], raw: &[u8]) -> Option<Vec<u8>> {
    let f = after(dict, "/Filter"); let mut names: Vec<String> = vec![];
    if let Some(v) = f { if v.first() == Some(&b'[') { let end = v.iter().position(|b| *b == b']').unwrap_or(v.len()); for t in v[1..end].split(|b| is_delim(*b) && *b != b'/').flat_map(|s| s.split(|b| *b == b'/')) { if !t.is_empty() { names.push(String::from_utf8_lossy(t).into_owned()); } } } else if v.first() == Some(&b'/') { names.extend(name_of(dict, "/Filter")); } }
    let mut data = raw.to_vec();
    for n in names { data = match n.as_str() { "FlateDecode" | "Fl" => inflate(&data)?, "ASCIIHexDecode" | "AHx" => hex(&data), "ASCII85Decode" | "A85" => a85(&data), _ => return None }; if data.len() > MAX_STREAM { return None; } }
    Some(data)
}
/// All indirect objects (including those packed in object streams).
fn objects(d: &[u8]) -> HashMap<u32, Obj> {
    let mut map: HashMap<u32, Obj> = HashMap::new(); let mut from = 0; let mut packed: Vec<(Vec<u8>, i64, i64)> = vec![];
    while let Some(p) = find(d, b"obj", from) {
        from = p + 3; if map.len() >= MAX_OBJECTS { break; }
        if p == 0 || !is_ws(d[p - 1]) || d.get(p + 3).map_or(false, |b| !is_delim(*b)) { continue; }
        // "<number> <generation> obj" in front
        let mut i = p - 1; while i > 0 && is_ws(d[i]) { i -= 1; } let ge = i + 1; while i > 0 && d[i].is_ascii_digit() { i -= 1; } if !is_ws(d[i]) { continue; } let gs = i + 1; if gs >= ge { continue; }
        while i > 0 && is_ws(d[i]) { i -= 1; } let ne = i + 1; while d[i].is_ascii_digit() { if i == 0 { break; } i -= 1; } let ns = if d[i].is_ascii_digit() { i } else { i + 1 }; if ns >= ne { continue; }
        let Some(num) = std::str::from_utf8(&d[ns..ne]).ok().and_then(|s| s.parse::<u32>().ok()) else { continue };
        let body_start = p + 3; let end = find(d, b"endobj", body_start).unwrap_or(d.len());
        let sk = find(d, b"stream", body_start).filter(|s| *s < end || find(d, b"endstream", *s).is_some());
        let (dict, stream) = match sk { Some(s) if s < end.max(s) && !d[body_start..s].windows(6).any(|w| w == b"endobj") => {
            let mut ds = s + 6; if d.get(ds) == Some(&b'\r') { ds += 1; } if d.get(ds) == Some(&b'\n') { ds += 1; }
            let dict = d[body_start..s].to_vec(); let len = int_of(&dict, "/Length").filter(|l| *l >= 0).map(|l| l as usize);
            let de = match len { Some(l) if d.get(ds + l..).map_or(false, |t| t.iter().take(12).collect::<Vec<_>>().len() > 0 && find(&d[ds + l..(ds + l + 12).min(d.len())], b"endstream", 0).is_some()) => ds + l, _ => find(d, b"endstream", ds).unwrap_or(d.len()) };
            from = de; (dict, d.get(ds..de).map(|x| x.to_vec())) }
            _ => { from = end; (d[body_start..end.min(d.len())].to_vec(), None) } };
        if name_of(&dict, "/Type").as_deref() == Some("ObjStm") { if let (Some(st), Some(n), Some(first)) = (&stream, int_of(&dict, "/N"), int_of(&dict, "/First")) { if let Some(dec) = decode(&dict, st) { packed.push((dec, n, first)); } } }
        map.insert(num, Obj { dict, stream });
    }
    for (dec, n, first) in packed { let mut hdr = vec![]; let mut i = 0; for _ in 0..n.clamp(0, 100_000) { let Some((a, j)) = int_at(&dec, i) else { break }; let Some((b, k)) = int_at(&dec, j) else { break }; hdr.push((a as u32, b as usize)); i = k; }
        for (k, (num, off)) in hdr.iter().enumerate() { let s = first as usize + off; let e = hdr.get(k + 1).map_or(dec.len(), |x| first as usize + x.1); if let Some(t) = dec.get(s..e.min(dec.len())) { map.entry(*num).or_insert(Obj { dict: t.to_vec(), stream: None }); } } }
    map
}
/// Character map of a font: code -> text; `width` is the code length in bytes.
#[derive(Default, Clone)]
struct Cmap { map: HashMap<u32, String>, width: usize }
fn parse_cmap(s: &[u8]) -> Cmap {
    let mut c = Cmap { width: 1, ..Default::default() }; let t = String::from_utf8_lossy(s);
    let hexes = |line: &str| -> Vec<String> { let mut v = vec![]; let mut cur = None::<String>; for ch in line.chars() { match (ch, cur.as_mut()) { ('<', None) => cur = Some(String::new()), ('>', Some(_)) => v.push(cur.take().unwrap()), (x, Some(s)) if x.is_ascii_hexdigit() => s.push(x), _ => {} } } v };
    let utf16 = |h: &str| -> String { let u: Vec<u16> = h.as_bytes().chunks(4).filter_map(|c| u16::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect(); char::decode_utf16(u).map(|r| r.unwrap_or('\u{FFFD}')).collect() };
    let mut mode = 0; // 1 bfchar, 2 bfrange
    for line in t.lines().take(200_000) {
        let l = line.trim(); if l.ends_with("beginbfchar") { mode = 1; continue; } if l.ends_with("beginbfrange") { mode = 2; continue; } if l.starts_with("endbf") { mode = 0; continue; }
        if mode == 0 { continue; } let h = hexes(l); if c.map.len() > 1_000_000 { break; }
        if mode == 1 && h.len() >= 2 { if let Ok(k) = u32::from_str_radix(&h[0], 16) { c.width = c.width.max(h[0].len().div_ceil(2)); c.map.insert(k, utf16(&h[1])); } }
        if mode == 2 && h.len() >= 3 { if let (Ok(lo), Ok(hi)) = (u32::from_str_radix(&h[0], 16), u32::from_str_radix(&h[1], 16)) { c.width = c.width.max(h[0].len().div_ceil(2)); let hi = hi.min(lo.saturating_add(65_535));
            if l.contains('[') { for (i, d) in h[2..].iter().enumerate() { if lo + (i as u32) <= hi { c.map.insert(lo + i as u32, utf16(d)); } } }
            else if let Ok(base) = u32::from_str_radix(&h[2], 16) { let w = h[2].len(); for k in lo..=hi { let v = base + (k - lo); let s = if w <= 4 { char::from_u32(v).map(String::from).unwrap_or_default() } else { String::new() }; c.map.insert(k, s); } } } }
    }
    c
}
fn win(b: u8) -> char { match b { 0x80 => '€', 0x85 => '…', 0x91 => '‘', 0x92 => '’', 0x93 => '“', 0x94 => '”', 0x95 => '•', 0x96 => '–', 0x97 => '—', c => c as char } }
struct Font { cmap: Option<Cmap>, two_byte: bool }
fn decode_text(f: &Font, s: &[u8], out: &mut String) {
    match &f.cmap {
        Some(c) => { let w = c.width.max(1); let mut i = 0; while i < s.len() { let code = s[i..(i + w).min(s.len())].iter().fold(0u32, |a, b| a << 8 | *b as u32); match c.map.get(&code) { Some(t) => out.push_str(t), None => if w == 1 { out.push(win(s[i])) } } i += w; } }
        None if f.two_byte => { for p in s.chunks(2) { let u = if p.len() == 2 { (p[0] as u32) << 8 | p[1] as u32 } else { p[0] as u32 }; if let Some(c) = char::from_u32(u) { if !c.is_control() { out.push(c); } } } }
        None => out.extend(s.iter().map(|b| win(*b))),
    }
}
enum Tok { Str(Vec<u8>), Arr(Vec<Tok>), Num(f64), Name(String), Op(String) }
fn lex(d: &[u8], i: &mut usize, depth: u32) -> Option<Tok> {
    while d.get(*i).map_or(false, |b| is_ws(*b)) { *i += 1; }
    let c = *d.get(*i)?;
    match c {
        b'%' => { while d.get(*i).map_or(false, |b| *b != b'\n' && *b != b'\r') { *i += 1; } lex(d, i, depth) }
        b'(' => { let (mut v, mut lvl) = (vec![], 1); *i += 1; while let Some(&b) = d.get(*i) { *i += 1; match b { b'\\' => { let n = *d.get(*i)?; *i += 1; match n { b'n' => v.push(b'\n'), b'r' => v.push(b'\r'), b't' => v.push(b'\t'), b'b' => v.push(8), b'f' => v.push(12), b'0'..=b'7' => { let mut o = (n - b'0') as u32; for _ in 0..2 { match d.get(*i) { Some(x @ b'0'..=b'7') => { o = o * 8 + (*x - b'0') as u32; *i += 1; } _ => break } } v.push(o as u8); } b'\r' => { if d.get(*i) == Some(&b'\n') { *i += 1; } } b'\n' => {} x => v.push(x) } }
            b'(' => { lvl += 1; v.push(b); } b')' => { lvl -= 1; if lvl == 0 { return Some(Tok::Str(v)); } v.push(b); } x => v.push(x) } } None }
        b'<' if d.get(*i + 1) == Some(&b'<') => { *i += 2; let mut lvl = 1; while lvl > 0 { if *i + 1 >= d.len() { return None; } if d[*i] == b'<' && d[*i + 1] == b'<' { lvl += 1; *i += 2; } else if d[*i] == b'>' && d[*i + 1] == b'>' { lvl -= 1; *i += 2; } else { *i += 1; } } Some(Tok::Op("<<>>".into())) }
        b'<' => { let e = d[*i..].iter().position(|b| *b == b'>')? + *i; let v = hex(&d[*i + 1..e]); *i = e + 1; Some(Tok::Str(v)) }
        b'[' => { if depth > 8 { return None; } *i += 1; let mut v = vec![]; loop { while d.get(*i).map_or(false, |b| is_ws(*b)) { *i += 1; } if d.get(*i)? == &b']' { *i += 1; return Some(Tok::Arr(v)); } v.push(lex(d, i, depth + 1)?); if v.len() > 1_000_000 { return None; } } }
        b']' | b')' | b'>' | b'{' | b'}' => { *i += 1; Some(Tok::Op(String::new())) }
        b'/' => { let s = *i + 1; let mut e = s; while d.get(e).map_or(false, |b| !is_delim(*b)) { e += 1; } *i = e; Some(Tok::Name(String::from_utf8_lossy(&d[s..e]).into_owned())) }
        _ => { let s = *i; let mut e = s; while d.get(e).map_or(false, |b| !is_delim(*b)) { e += 1; } if e == s { e += 1; } *i = e; let t = String::from_utf8_lossy(&d[s..e]); match t.parse::<f64>() { Ok(n) => Some(Tok::Num(n)), Err(_) => Some(Tok::Op(t.into_owned())) } }
    }
}
fn page_text(content: &[u8], fonts: &HashMap<String, usize>, font_list: &[Font]) -> Vec<String> {
    let (mut lines, mut cur): (Vec<String>, String) = (vec![], String::new()); let (mut i, mut args): (usize, Vec<Tok>) = (0, vec![]); let mut font: Option<usize> = None; let mut last_y: Option<f64> = None;
    let nl = |lines: &mut Vec<String>, cur: &mut String| { let t = cur.trim_end().to_string(); if !t.is_empty() { lines.push(t); } cur.clear(); };
    let show = |cur: &mut String, s: &[u8], font: Option<usize>| { match font.and_then(|f| font_list.get(f)) { Some(f) => decode_text(f, s, cur), None => cur.extend(s.iter().map(|b| win(*b))) } };
    let mut guard = 0usize;
    while let Some(t) = lex(content, &mut i, 0) { guard += 1; if guard > 5_000_000 { break; }
        match t {
            Tok::Op(op) => { match op.as_str() {
                "Tf" => if let Some(Tok::Name(n)) = args.iter().rev().nth(1) { font = fonts.get(n).copied(); },
                "Tj" => if let Some(Tok::Str(s)) = args.last() { show(&mut cur, s, font); },
                "'" | "\"" => { nl(&mut lines, &mut cur); if let Some(Tok::Str(s)) = args.last() { show(&mut cur, s, font); } }
                "TJ" => if let Some(Tok::Arr(a)) = args.last() { for x in a { match x { Tok::Str(s) => show(&mut cur, s, font), Tok::Num(n) if *n < -250. && !cur.ends_with(' ') && !cur.is_empty() => cur.push(' '), _ => {} } } },
                "Td" | "TD" => { if let (Some(Tok::Num(x)), Some(Tok::Num(y))) = (args.iter().rev().nth(1), args.last()) { if y.abs() > 0.5 { nl(&mut lines, &mut cur); } else if *x > 0.5 && !cur.ends_with(' ') && !cur.is_empty() { cur.push(' '); } } }
                "T*" => nl(&mut lines, &mut cur),
                "Tm" => if let Some(Tok::Num(y)) = args.last() { match last_y { Some(p) if (p - y).abs() > 1.0 => nl(&mut lines, &mut cur), Some(_) if !cur.ends_with(' ') && !cur.is_empty() => cur.push(' '), _ => {} } last_y = Some(*y); },
                "ET" => nl(&mut lines, &mut cur),
                _ => {} } args.clear(); }
            other => { args.push(other); if args.len() > 64 { args.remove(0); } }
        } }
    nl(&mut lines, &mut cur); lines
}
fn join_wrapped(lines: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for l in lines { if let Some(p) = out.last_mut() { let cont = p.chars().last().map_or(false, |c| c.is_alphanumeric() || c == ',') && l.chars().next().map_or(false, |c| c.is_lowercase()); if cont { p.push(' '); p.push_str(&l); continue; } } out.push(l); }
    out
}
pub fn read(d: &[u8]) -> Result<Doc, String> {
    if !d.starts_with(b"%PDF") && find(&d[..d.len().min(1024)], b"%PDF", 0).is_none() { return Err("PDF: not a PDF file".into()); }
    let objs = objects(d); if objs.is_empty() { return Err("PDF: no objects found (damaged file?)".into()); }
    if find(d, b"/Encrypt", d.len().saturating_sub(4096)).is_some() || objs.values().any(|o| o.dict.windows(8).any(|w| w == b"/Encrypt") && name_of(&o.dict, "/Type").is_none() && o.stream.is_none()) { return Err("PDF: encrypted PDFs are not supported".into()); }
    // pages in reading order
    let root = objs.values().find(|o| name_of(&o.dict, "/Type").as_deref() == Some("Catalog")).and_then(|o| refs_of(&o.dict, "/Pages").first().copied());
    let (mut pages, mut seen): (Vec<(u32, Option<Vec<u8>>)>, HashSet<u32>) = (vec![], HashSet::new());
    fn walk(id: u32, objs: &HashMap<u32, Obj>, res: Option<Vec<u8>>, pages: &mut Vec<(u32, Option<Vec<u8>>)>, seen: &mut HashSet<u32>, depth: u32) {
        if depth > 32 || pages.len() >= MAX_PAGES || !seen.insert(id) { return; } let Some(o) = objs.get(&id) else { return };
        let res = if after(&o.dict, "/Resources").is_some() { Some(o.dict.clone()) } else { res };
        match name_of(&o.dict, "/Type").as_deref() { Some("Pages") => for k in refs_of(&o.dict, "/Kids") { walk(k, objs, res.clone(), pages, seen, depth + 1); }, _ => pages.push((id, res)) }
    }
    if let Some(r) = root { walk(r, &objs, None, &mut pages, &mut seen, 0); }
    if pages.is_empty() { let mut ids: Vec<u32> = objs.iter().filter(|(_, o)| name_of(&o.dict, "/Type").as_deref() == Some("Page")).map(|(k, _)| *k).collect(); ids.sort(); pages = ids.into_iter().take(MAX_PAGES).map(|i| (i, None)).collect(); }
    if pages.is_empty() { return Err("PDF: no pages found".into()); }
    let mut font_cache: HashMap<u32, usize> = HashMap::new(); let mut font_list: Vec<Font> = vec![]; let mut paras: Vec<Para> = vec![]; let mut total = 0usize;
    for (pid, res) in pages {
        let Some(page) = objs.get(&pid) else { continue }; let rdict = res.unwrap_or_else(|| page.dict.clone());
        // font resources: name -> font object (direct dictionary or a reference)
        let mut fonts: HashMap<String, usize> = HashMap::new();
        let resource_text: Vec<u8> = match after(&rdict, "/Resources") { Some(v) if ref_at(v, 0).is_some() => objs.get(&ref_at(v, 0).unwrap().0).map(|o| o.dict.clone()).unwrap_or_default(), Some(v) => v.to_vec(), None => rdict.clone() };
        let fdict: Vec<u8> = match after(&resource_text, "/Font") { Some(v) if ref_at(v, 0).is_some() => objs.get(&ref_at(v, 0).unwrap().0).map(|o| o.dict.clone()).unwrap_or_default(), Some(v) => v.to_vec(), None => vec![] };
        let fd = &fdict[..]; let mut i = 0; while fd.get(i).map_or(false, |b| is_ws(*b)) { i += 1; } if fd[i.min(fd.len())..].starts_with(b"<<") { i += 2; }
        loop { while fd.get(i).map_or(false, |b| is_ws(*b)) { i += 1; } if fd.get(i) != Some(&b'/') { break; } let s = i + 1; let mut e = s; while fd.get(e).map_or(false, |b| !is_delim(*b)) { e += 1; } let name = String::from_utf8_lossy(&fd[s..e]).into_owned();
            match ref_at(fd, e) { Some((fid, j)) => { i = j;
                let idx = *font_cache.entry(fid).or_insert_with(|| { let fo = objs.get(&fid); let cmap = fo.and_then(|o| refs_of(&o.dict, "/ToUnicode").first().and_then(|r| objs.get(r)).and_then(|c| c.stream.as_ref().and_then(|s| decode(&c.dict, s)))).map(|b| parse_cmap(&b));
                    let two = fo.map_or(false, |o| name_of(&o.dict, "/Subtype").as_deref() == Some("Type0")); font_list.push(Font { cmap, two_byte: two }); font_list.len() - 1 }); fonts.insert(name, idx); }
                None => break } if fonts.len() > 10_000 { break; } }
        let mut content = vec![]; for c in refs_of(&page.dict, "/Contents") { if let Some(o) = objs.get(&c) { if let Some(s) = &o.stream { if let Some(dec) = decode(&o.dict, s) { total += dec.len(); content.extend(dec); content.push(b'\n'); } } } if total > 4 * MAX_STREAM { break; } }
        let lines = join_wrapped(page_text(&content, &fonts, &font_list));
        if !lines.is_empty() { if !paras.is_empty() { paras.push(Para::default()); } for l in lines { paras.push(Para::plain(&l.chars().filter(|c| !c.is_control() || *c == '\t').collect::<String>())); } }
    }
    if paras.is_empty() { return Err("PDF: no text found (scanned PDF, or text stored in an unsupported way)".into()); }
    Ok(Doc { paras, ..Default::default() })
}
#[cfg(test)]
mod tests { use super::*;
    fn pdf(content: &str, extra_objs: &str) -> Vec<u8> {
        format!("%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n3 0 obj\n<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F1 5 0 R /F2 6 0 R >> >> >>\nendobj\n4 0 obj\n<< /Length {} >>\nstream\n{}\nendstream\nendobj\n5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n6 0 obj\n<< /Type /Font /Subtype /Type0 /BaseFont /X /ToUnicode 7 0 R >>\nendobj\n{extra_objs}trailer\n<< /Root 1 0 R >>\n%%EOF\n", content.len(), content).into_bytes()
    }
    const CMAP: &str = "7 0 obj\n<< /Length 200 >>\nstream\n/CIDInit begincmap\n1 begincodespacerange <0000> <FFFF> endcodespacerange\n2 beginbfchar\n<0001> <D55C>\n<0002> <AE00>\nendbfchar\n1 beginbfrange\n<0010> <0012> <0041>\nendbfrange\nendcmap\nendstream\nendobj\n";
    #[test] fn extracts_lines_unicode_and_escapes() {
        let c = "BT /F1 12 Tf 72 700 Td (Hello \\(world\\) caf\\351) Tj 0 -14 Td [(Ke) -300 (rn)] TJ ET\nBT /F2 12 Tf 72 650 Td <00010002> Tj <001000110012> Tj ET";
        let d = read(&pdf(c, CMAP)).unwrap(); let t: Vec<String> = d.paras.iter().map(|p| p.text()).collect();
        assert_eq!(t, ["Hello (world) café", "Ke rn", "한글ABC"]);
    }
    #[test] fn flate_streams_and_wrapped_lines() {
        let content = "BT /F1 12 Tf 72 700 Td (This sentence is wrapped) Tj 0 -14 Td (onto a second line.) Tj 0 -14 Td (New paragraph) Tj ET";
        let z = { let mut v = vec![0x78, 0x9C]; v.extend(miniz_oxide::deflate::compress_to_vec(content.as_bytes(), 6)); v.extend([0, 0, 0, 0]); v };
        let mut f = b"%PDF-1.5\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Kids [3 0 R] >>\nendobj\n3 0 obj\n<< /Type /Page /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>\nendobj\n5 0 obj\n<< /Subtype /Type1 >>\nendobj\n".to_vec();
        f.extend(format!("4 0 obj\n<< /Filter /FlateDecode /Length {} >>\nstream\n", z.len()).as_bytes()); f.extend(&z); f.extend(b"\nendstream\nendobj\n%%EOF");
        let t: Vec<String> = read(&f).unwrap().paras.iter().map(|p| p.text()).collect(); assert_eq!(t, ["This sentence is wrapped onto a second line.", "New paragraph"]);
    }
    #[test] fn objects_packed_in_object_streams() {
        let bodies = ["<< /Type /Catalog /Pages 2 0 R >>", "<< /Type /Pages /Kids [3 0 R] >>", "<< /Type /Page /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>"];
        let mut hdr = String::new(); let mut data = String::new(); for (i, b) in bodies.iter().enumerate() { hdr.push_str(&format!("{} {} ", i + 1, data.len())); data.push_str(b); data.push(' '); }
        let content = "BT /F1 12 Tf (Packed objects work) Tj ET";
        let f = format!("%PDF-1.5\n10 0 obj\n<< /Type /ObjStm /N 3 /First {} /Length {} >>\nstream\n{}{}\nendstream\nendobj\n4 0 obj\n<< /Length {} >>\nstream\n{}\nendstream\nendobj\n5 0 obj\n<< /Subtype /Type1 >>\nendobj\n%%EOF", hdr.len(), hdr.len() + data.len(), hdr, data, content.len(), content);
        assert_eq!(read(f.as_bytes()).unwrap().paras[0].text(), "Packed objects work");
    }
    #[test] fn errors_and_robustness() {
        assert!(read(b"hello").is_err()); assert!(read(b"%PDF-1.4\n%%EOF").is_err());
        let enc = pdf("BT ET", "8 0 obj\n<< /Filter /Standard /V 1 >>\nendobj\n").iter().copied().chain(b"/Encrypt 8 0 R".iter().copied()).collect::<Vec<u8>>(); let _ = read(&enc);
        let base = pdf("BT /F1 12 Tf (Hello) Tj ET", CMAP); use std::time::Duration;
        omni_common::fuzz::check(&base, 202648, 6000, Duration::from_secs(3), |d| { let _ = read(d); }).unwrap();
        // pathological content: deep arrays, huge numbers of operators
        let mut c = "BT ".to_string(); c.push_str(&"[".repeat(5000)); c.push_str(&"(a) Tj ".repeat(20000)); c.push_str("ET"); let _ = read(&pdf(&c, ""));
    }
}
