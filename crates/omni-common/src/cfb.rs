// SPDX-License-Identifier: GPL-3.0-only
//! Read-only OLE2 / Compound File Binary reader (used by .doc, later .hwp).
const END: u32 = 0xFFFF_FFFE;
fn u16at(d: &[u8], o: usize) -> usize { d.get(o..o + 2).map_or(0, |x| x[0] as usize | (x[1] as usize) << 8) }
fn u32at(d: &[u8], o: usize) -> u32 { d.get(o..o + 4).map_or(0, |x| u32::from_le_bytes([x[0], x[1], x[2], x[3]])) }
pub struct Cfb<'a> { d: &'a [u8], ss: usize, fat: Vec<u32>, mfat: Vec<u32>, mini: Vec<u8>, dir: Vec<(String, u32, usize)>, cutoff: usize }
impl<'a> Cfb<'a> {
    /// Sector chain from `start`; stops at the end marker, at a sector seen before (cycles) and at the number of sectors the file can hold.
    fn chain(&self, start: u32, fat: &[u32]) -> Vec<u32> {
        let (mut v, mut s, mut seen) = (vec![], start, std::collections::HashSet::new()); let cap = fat.len().min(self.d.len() / 64 + 1);
        while s < 0xFFFF_FFF0 && v.len() < cap && seen.insert(s) { v.push(s); s = fat.get(s as usize).copied().unwrap_or(END); } v
    }
    fn sector(&self, id: u32) -> &'a [u8] { let o = (id as usize + 1) * self.ss; self.d.get(o..(o + self.ss).min(self.d.len())).unwrap_or(&[]) }
    pub fn open(d: &'a [u8]) -> Result<Self, String> {
        if d.len() < 512 || d[..8] != [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1] { return Err("not an OLE2 compound file".into()); }
        let (shift, mshift) = (u16at(d, 0x1E), u16at(d, 0x20)); if !(7..=16).contains(&shift) { return Err("bad sector size".into()); }
        let mut c = Cfb { d, ss: 1 << shift, fat: vec![], mfat: vec![], mini: vec![], dir: vec![], cutoff: u32at(d, 0x38) as usize };
        let max_secs = d.len() / (1 << shift) + 1; // no valid file has more sectors than this
        let mut fat_secs: Vec<u32> = (0..109).map(|i| u32at(d, 0x4C + i * 4)).filter(|&s| s < 0xFFFF_FFF0).collect();
        let mut dif = u32at(d, 0x44);
        for _ in 0..(u32at(d, 0x48) as usize).min(max_secs) { if dif >= 0xFFFF_FFF0 { break; } let s = c.sector(dif); for i in 0..(c.ss / 4 - 1) { let v = u32at(s, i * 4); if v < 0xFFFF_FFF0 { fat_secs.push(v); } } dif = u32at(s, c.ss - 4); }
        fat_secs.truncate(max_secs);
        for s in fat_secs { let b = c.sector(s); c.fat.extend((0..b.len() / 4).map(|i| u32at(b, i * 4))); }
        let dir_bytes: Vec<u8> = c.chain(u32at(d, 0x30), &c.fat).iter().flat_map(|&s| c.sector(s).to_vec()).collect();
        for e in dir_bytes.chunks_exact(128) {
            let n = u16at(e, 0x40).saturating_sub(2) / 2; let name: String = char::decode_utf16((0..n).map(|i| u16at(e, i * 2) as u16)).map(|r| r.unwrap_or('?')).collect();
            c.dir.push((if e[0x42] == 5 { "\0root".into() } else { name }, u32at(e, 0x74), u32at(e, 0x78) as usize));
        }
        let mf: Vec<u8> = c.chain(u32at(d, 0x3C), &c.fat).iter().flat_map(|&s| c.sector(s).to_vec()).collect();
        c.mfat = (0..mf.len() / 4).map(|i| u32at(&mf, i * 4)).collect();
        let _ = mshift;
        if let Some((_, st, sz)) = c.dir.first().cloned() { let mut m: Vec<u8> = c.chain(st, &c.fat).iter().flat_map(|&s| c.sector(s).to_vec()).collect(); m.truncate(sz); c.mini = m; }
        Ok(c)
    }
    pub fn stream(&self, name: &str) -> Option<Vec<u8>> {
        let (_, start, size) = self.dir.iter().skip(1).find(|e| e.0 == name)?.clone();
        // collect only as many sectors as the declared size needs (a corrupt chain must not multiply memory use)
        let (unit, need) = if size < self.cutoff { (64, size.div_ceil(64)) } else { (self.ss, size.div_ceil(self.ss)) };
        let mut out: Vec<u8> = if size < self.cutoff { self.chain(start, &self.mfat).iter().take(need).flat_map(|&s| self.mini.get(s as usize * 64..(s as usize + 1) * 64).unwrap_or(&[]).to_vec()).collect() }
            else { self.chain(start, &self.fat).iter().take(need).flat_map(|&s| self.sector(s).to_vec()).collect() };
        let _ = unit; out.truncate(size); Some(out)
    }
}

/// Writes a compound file (version 3, 512 byte sectors) with the given root-level streams. Every stream is padded to
/// at least 4096 bytes so it lives in the regular sector area (no mini stream is needed). Fails above ~7 MB of data.
pub fn write(streams: &[(&str, Vec<u8>)]) -> Result<Vec<u8>, String> {
    const SS: usize = 512;
    let data: Vec<Vec<u8>> = streams.iter().map(|s| { let mut v = s.1.clone(); v.resize(v.len().max(4096).div_ceil(SS) * SS, 0); v }).collect();
    let ndir = (streams.len() + 1).div_ceil(4); let dsecs: usize = data.iter().map(|d| d.len() / SS).sum();
    let mut nfat = 1; while nfat * 128 < nfat + ndir + dsecs { nfat += 1; }
    if nfat > 109 { return Err("compound file too large to write (limit about 7 MB)".into()); }
    let total = nfat + ndir + dsecs; let mut f = vec![0u8; SS * (1 + total)];
    f[..8].copy_from_slice(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]);
    let put = |f: &mut Vec<u8>, o: usize, v: u32| f[o..o + 4].copy_from_slice(&v.to_le_bytes());
    f[0x18..0x1A].copy_from_slice(&0x3Eu16.to_le_bytes()); f[0x1A..0x1C].copy_from_slice(&3u16.to_le_bytes()); f[0x1C..0x1E].copy_from_slice(&0xFFFEu16.to_le_bytes());
    f[0x1E..0x20].copy_from_slice(&9u16.to_le_bytes()); f[0x20..0x22].copy_from_slice(&6u16.to_le_bytes());
    for (o, v) in [(0x2C, nfat as u32), (0x30, nfat as u32), (0x38, 4096), (0x3C, 0xFFFF_FFFE), (0x40, 0), (0x44, 0xFFFF_FFFE), (0x48, 0)] { put(&mut f, o, v); }
    for i in 0..109 { put(&mut f, 0x4C + i * 4, if i < nfat { i as u32 } else { 0xFFFF_FFFF }); }
    let mut fat = vec![0xFFFF_FFFFu32; nfat * 128];
    for s in fat.iter_mut().take(nfat) { *s = 0xFFFF_FFFD; }
    for k in 0..ndir { fat[nfat + k] = if k + 1 == ndir { 0xFFFF_FFFE } else { (nfat + k + 1) as u32 }; }
    let (mut starts, mut next) = (vec![], nfat + ndir);
    for d in &data { starts.push(next); let n = d.len() / SS; for k in 0..n { fat[next + k] = if k + 1 == n { 0xFFFF_FFFE } else { (next + k + 1) as u32 }; } next += n; }
    for (i, v) in fat.iter().enumerate() { put(&mut f, SS + i * 4, *v); }
    // directory: a balanced search tree ordered like the spec (name length, then upper-case name)
    let mut order: Vec<usize> = (0..streams.len()).collect();
    order.sort_by_key(|&i| (streams[i].0.encode_utf16().count(), streams[i].0.to_uppercase()));
    let (mut left, mut right) = (vec![0xFFFF_FFFFu32; streams.len() + 1], vec![0xFFFF_FFFFu32; streams.len() + 1]);
    fn build(ord: &[usize], l: &mut Vec<u32>, r: &mut Vec<u32>) -> u32 {
        if ord.is_empty() { return 0xFFFF_FFFF; } let m = ord.len() / 2; let id = ord[m] + 1;
        l[id] = build(&ord[..m], l, r); r[id] = build(&ord[m + 1..], l, r); id as u32
    }
    let root_child = build(&order, &mut left, &mut right);
    let dir0 = SS * (1 + nfat);
    for k in 0..=streams.len() {
        let (name, ty, start, size, child) = if k == 0 { ("Root Entry".to_string(), 5u8, 0xFFFF_FFFEu32, 0usize, root_child) } else { (streams[k - 1].0.to_string(), 2u8, starts[k - 1] as u32, data[k - 1].len().min(streams[k - 1].1.len().max(4096)), 0xFFFF_FFFF) };
        let e = dir0 + k * 128; let units: Vec<u16> = name.encode_utf16().take(31).collect();
        for (j, c) in units.iter().enumerate() { f[e + j * 2..e + j * 2 + 2].copy_from_slice(&c.to_le_bytes()); }
        f[e + 0x40..e + 0x42].copy_from_slice(&(((units.len() + 1) * 2) as u16).to_le_bytes()); f[e + 0x42] = ty; f[e + 0x43] = 1;
        put(&mut f, e + 0x44, left[k]); put(&mut f, e + 0x48, right[k]); put(&mut f, e + 0x4C, child); put(&mut f, e + 0x74, start); put(&mut f, e + 0x78, size as u32);
    }
    for k in streams.len() + 1..ndir * 4 { let e = dir0 + k * 128; for o in [0x44, 0x48, 0x4C] { put(&mut f, e + o, 0xFFFF_FFFF); } }
    for (k, d) in data.iter().enumerate() { let o = SS * (1 + starts[k]); f[o..o + d.len()].copy_from_slice(d); }
    Ok(f)
}
#[cfg(test)]
mod tests { use super::*;
    fn sample() -> Vec<u8> { write(&[("Workbook", (0..9000u32).map(|i| (i % 251) as u8).collect()), ("Current User", vec![1, 2, 3]), ("PowerPoint Document", vec![7; 5000])]).unwrap() }
    #[test] fn write_then_read() {
        let f = sample(); let c = Cfb::open(&f).unwrap();
        assert_eq!(c.stream("Workbook").unwrap().len(), 9000 .max(4096)); assert_eq!(c.stream("Workbook").unwrap()[250], 250);
        assert_eq!(&c.stream("Current User").unwrap()[..3], &[1, 2, 3]); assert_eq!(c.stream("PowerPoint Document").unwrap().len(), 5000); assert!(c.stream("missing").is_none());
        // 120 KB needs more than one FAT sector
        let big = write(&[("A", vec![9; 120_000])]).unwrap(); assert_eq!(Cfb::open(&big).unwrap().stream("A").unwrap()[119_999], 9);
        assert!(write(&[("A", vec![0; 8_000_000])]).is_err());
    }
    #[test] fn corrupt_chains_do_not_blow_up() {
        use std::time::Duration;
        crate::fuzz::check(&sample(), 7, 4000, Duration::from_secs(2), |d| { if let Ok(c) = Cfb::open(d) { for n in ["Workbook", "Current User", "PowerPoint Document", "WordDocument"] { let _ = c.stream(n); } } }).unwrap();
        // DIFAT / FAT cycles: every FAT entry points at sector 0, DIFAT count is huge
        let mut f = sample(); f[0x48..0x4C].copy_from_slice(&u32::MAX.to_le_bytes()); f[0x44..0x48].copy_from_slice(&0u32.to_le_bytes());
        let t = std::time::Instant::now(); if let Ok(c) = Cfb::open(&f) { let _ = c.stream("Workbook"); } assert!(t.elapsed() < Duration::from_secs(2));
        let mut g = sample(); for i in 0..128 { g[512 + i * 4..512 + i * 4 + 4].copy_from_slice(&0u32.to_le_bytes()); } if let Ok(c) = Cfb::open(&g) { let _ = c.stream("Workbook"); }
    }
}
