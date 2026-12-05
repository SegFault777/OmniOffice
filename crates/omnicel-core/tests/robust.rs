// SPDX-License-Identifier: GPL-3.0-only
//! Robustness: damaged spreadsheets must give an error or a workbook, never a panic or a hang (build 202648a).
use omni_common::fuzz;
use omnicel_core::{xlsx, Sheet, Workbook};
use std::time::Duration;

fn sample() -> Workbook {
    let mut a = Sheet::default();
    for (r, row) in [["Item", "Qty", "Price", "Total"], ["Pen", "2", "1.5", "=B2*C2"], ["Ink", "3", "10", "=B3*C3"], ["Sum", "=SUM(B2:B3)", "", "=SUM(D2:D3)"], ["text with <&> chars", "한글", "\"quoted\"", "=IF(B2>1,\"yes\",\"no\")"]].iter().enumerate() { for (c, v) in row.iter().enumerate() { a.set(r as u32, c as u32, v); } }
    a.freeze = (1, 1); a.set_col_width(2, 40.); a.hidden.insert(3);
    let mut b = Sheet::default(); b.set(0, 0, "=Sheet1!A1"); b.set(1, 1, "5"); b.set(2, 2, "=A1+B2");
    Workbook { sheets: vec![("Data".into(), a), ("Second & <sheet>".into(), b)] }
}
fn n() -> usize { std::env::var("OMNI_FUZZ").ok().and_then(|v| v.parse().ok()).unwrap_or(1500) }
fn run(name: &str, bytes: &[u8], f: fn(&[u8]) -> Result<Workbook, String>) {
    fuzz::check(bytes, 202648, n(), Duration::from_secs(3), move |d| { if let Ok(wb) = f(d) { for (_, s) in &wb.sheets { let (r, c) = s.dims(); for i in 0..r.min(50) { for j in 0..c.min(50) { let _ = s.display(i, j); } } } } }).unwrap_or_else(|m| panic!("{name}: {m}"));
}
#[test] fn xlsx_and_omc() {
    let wb = sample(); let x = xlsx::write(&wb); assert!(xlsx::read(&x).is_ok()); run("xlsx", &x, xlsx::read);
    let o = wb.to_omc(); assert!(Workbook::from_omc(&o).is_ok()); run("omc", &o, Workbook::from_omc);
}
#[test] fn hostile_formulas_and_inputs() {
    for d in [&b""[..], b"PK", b"PK\x03\x04", &[0u8; 100][..]] { let _ = xlsx::read(d); let _ = Workbook::from_omc(d); }
    // deeply nested and circular formulas must be evaluated safely
    let mut s = Sheet::default(); s.set(0, 0, "=B1"); s.set(0, 1, "=A1"); s.set(1, 0, &format!("{}1{}", "(".repeat(5000), ")".repeat(5000))); s.set(2, 0, &format!("={}", "-".repeat(20000))); s.set(3, 0, "=A4"); s.set(4, 0, "=SUM(A1:ZZ99999)"); s.set(5, 0, "=\"unterminated");
    let t = std::time::Instant::now(); for r in 0..6 { let _ = s.display(r, 0); let _ = s.eval(r, 0); } assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
}
