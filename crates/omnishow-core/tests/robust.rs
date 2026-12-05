// SPDX-License-Identifier: GPL-3.0-only
//! Robustness: damaged presentations must give an error or a deck, never a panic or a hang (build 202648a).
use omni_common::fuzz;
use omnishow_core::{pptx, Deck};
use std::time::Duration;

fn sample() -> Deck { Deck::from_markdown("# Title slide\n- first point\n- second point\n\n---\n# Second 한글\n- more & <less>\n\n> speaker notes here\n") }
fn n() -> usize { std::env::var("OMNI_FUZZ").ok().and_then(|v| v.parse().ok()).unwrap_or(1500) }
fn run(name: &str, bytes: &[u8], f: fn(&[u8]) -> Result<Deck, String>) { fuzz::check(bytes, 202648, n(), Duration::from_secs(3), move |d| f(d)).unwrap_or_else(|m| panic!("{name}: {m}")); }
#[test] fn pptx_and_oms() {
    let d = sample(); let p = pptx::write(&d); assert!(pptx::read(&p).is_ok()); run("pptx", &p, pptx::read);
    let o = d.to_oms(); assert!(Deck::from_oms(&o).is_ok()); run("oms", &o, Deck::from_oms);
}
#[test] fn hostile_inputs() { for d in [&b""[..], b"PK", b"PK\x03\x04", &[0u8; 100][..]] { let _ = pptx::read(d); let _ = Deck::from_oms(d); } }
