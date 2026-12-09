// SPDX-License-Identifier: GPL-3.0-only
//! `eval_tool <file> <column letter>`: prints "row<TAB>calculated value" for every formula cell of that column on the first sheet (used by tools/interop_lo.py).
fn main() {
    let a: Vec<String> = std::env::args().collect(); let ext = a[1].rsplit('.').next().unwrap_or("").to_lowercase();
    let wb = omnicel_core::open::load(&ext, &std::fs::read(&a[1]).unwrap()).unwrap(); let sh = &wb.sheets[0].1; let col = a[2].to_ascii_uppercase().bytes().fold(0u32, |x, b| x * 26 + (b - b'A') as u32 + 1) - 1;
    for r in 0..sh.dims().0 { if sh.raw(r, col).starts_with('=') { println!("{}\t{}", r + 1, sh.eval(r, col).show()); } }
}
