// SPDX-License-Identifier: GPL-3.0-only
//! Robustness testing helper: derives damaged variants of a valid file and checks that a reader returns
//! (Ok or Err) quickly instead of panicking or hanging. Deterministic: the same seed gives the same variants.
use std::time::{Duration, Instant};
pub struct Rng(u64);
impl Rng {
    pub fn new(seed: u64) -> Rng { Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1) }
    pub fn next(&mut self) -> u64 { self.0 ^= self.0 >> 12; self.0 ^= self.0 << 25; self.0 ^= self.0 >> 27; self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) }
    pub fn below(&mut self, n: usize) -> usize { if n == 0 { 0 } else { (self.next() % n as u64) as usize } }
}
/// The `i`-th damaged variant of `src` (kind chosen by the random stream) and a short description of what was done.
pub fn mutate(src: &[u8], rng: &mut Rng) -> (Vec<u8>, String) {
    let mut d = src.to_vec(); let n = d.len().max(1);
    match rng.below(8) {
        0 => { let at = rng.below(n); d.truncate(at); (d, format!("truncate at {at}")) }
        1 => { let k = 1 + rng.below(8); for _ in 0..k { let at = rng.below(n); if let Some(b) = d.get_mut(at) { *b ^= 1 << rng.below(8); } } (d, format!("flip {k} bits")) }
        2 => { let (a, l) = (rng.below(n), 1 + rng.below(64)); for b in d.iter_mut().skip(a).take(l) { *b = 0; } (d, format!("zero {l} bytes at {a}")) }
        3 => { let a = rng.below(n); let v = [0xFFu8, 0x7F, 0x80, 0x00][rng.below(4)]; for b in d.iter_mut().skip(a).take(4) { *b = v; } (d, format!("set 4 bytes at {a} to {v:#x}")) }
        4 => { let (a, l) = (rng.below(n), 1 + rng.below(128)); let end = (a + l).min(d.len()); if a < end { d.drain(a..end); } (d, format!("delete {l} bytes at {a}")) }
        5 => { let (a, l) = (rng.below(n), 1 + rng.below(128)); let chunk: Vec<u8> = d.iter().skip(a).take(l).copied().collect(); let at = rng.below(n); d.splice(at..at, chunk); (d, format!("duplicate {l} bytes from {a} to {at}")) }
        6 => { let at = rng.below(n); let l = 1 + rng.below(32); let junk: Vec<u8> = (0..l).map(|_| rng.below(256) as u8).collect(); d.splice(at..at, junk); (d, format!("insert {l} random bytes at {at}")) }
        _ => { let k = 1 + rng.below(32); for _ in 0..k { let at = rng.below(n); if let Some(b) = d.get_mut(at) { *b = rng.below(256) as u8; } } (d, format!("randomise {k} bytes")) }
    }
}
/// Runs `read` on `count` damaged variants of `src`. Err(description) for the first variant that panics or takes longer than `max`.
pub fn check<R, F: Fn(&[u8]) -> R>(src: &[u8], seed: u64, count: usize, max: Duration, read: F) -> Result<(), String> {
    let mut rng = Rng::new(seed);
    for i in 0..count {
        let (d, what) = mutate(src, &mut rng); let t = Instant::now();
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| { let _ = read(&d); }));
        if r.is_err() { return Err(format!("panic on variant {i} (seed {seed}): {what}")); }
        if t.elapsed() > max { return Err(format!("variant {i} (seed {seed}) took {:?}: {what}", t.elapsed())); }
    }
    Ok(())
}
#[cfg(test)]
mod tests { use super::*;
    #[test] fn deterministic_and_detects_panics() {
        let src: Vec<u8> = (0..200).map(|i| i as u8).collect();
        let (a, _) = mutate(&src, &mut Rng::new(5)); let (b, _) = mutate(&src, &mut Rng::new(5)); assert_eq!(a, b);
        assert!(check(&src, 1, 200, Duration::from_secs(1), |d| d.len()).is_ok());
        let e = check(&src, 1, 200, Duration::from_secs(1), |d| { if d.len() < 100 { panic!("boom"); } }).unwrap_err(); assert!(e.contains("panic"), "{e}");
    }
}
