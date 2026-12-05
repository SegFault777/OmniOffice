// SPDX-License-Identifier: GPL-3.0-only
//! Interop helper used by tools/interop_test.py: `xlsx_tool demo OUT.xlsx` writes a demo workbook, `xlsx_tool dump IN.xlsx` prints its cells.
use omnicel_core::{xls, xlsx, NumFmt, Sheet, Workbook};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    match a.get(1).map(|s| s.as_str()) {
        Some("demo") => {
            let mut s = Sheet::default();
            for (r, row) in [["Item", "Qty", "Price", "Total"], ["Pen", "3", "1.5", "=B2*C2"], ["사과", "2", "0.25", "=B3*C3"], ["Sum", "=SUM(B2:B3)", "", "=SUM(D2:D3)"]].iter().enumerate() { for (c, v) in row.iter().enumerate() { s.set(r as u32, c as u32, v); } }
            s.update_fmt(0, 0, 0, 3, |f| { f.bold = true; f.fill = Some(0xD9EAD3); }); s.update_fmt(1, 2, 2, 3, |f| f.num = NumFmt::Currency); s.set_col_width(0, 150.); s.freeze = (1, 0);
            std::fs::write(&a[2], xlsx::write(&Workbook { sheets: vec![("Data".into(), s)] })).unwrap();
        }
        Some("dump") => { let w = xlsx::read(&std::fs::read(&a[2]).unwrap()).unwrap();
            for (n, s) in &w.sheets { println!("[{n}] freeze={:?}", s.freeze); let (rows, cols) = s.dims(); for r in 0..rows { for c in 0..cols { if !s.raw(r, c).is_empty() { println!("{}{}\t{}\t{}\t{:?}", omnicel_core::col_name(c), r + 1, s.raw(r, c), s.display(r, c), s.fmt(r, c)); } } } } }
        Some("demo-xls") => { let w = Workbook { sheets: vec![("Data".into(), { let mut s = Sheet::default();
                for (r, row) in [["Item", "Qty", "Price"], ["Pen", "3", "1.5"], ["사과", "2", "0.25"], ["Sum", "=SUM(B2:B3)", ""]].iter().enumerate() { for (c, v) in row.iter().enumerate() { s.set(r as u32, c as u32, v); } }
                s.update_fmt(0, 0, 0, 2, |f| f.bold = true); s.update_fmt(1, 2, 2, 2, |f| f.num = NumFmt::Percent); s.set_col_width(0, 150.); s.freeze = (1, 0); s }), ("Two".into(), Sheet::default())] };
            let (b, warn) = xls::write(&w).unwrap(); std::fs::write(&a[2], b).unwrap(); for x in warn { eprintln!("warning: {x}"); } }
        Some("dump-xls") => { let w = xls::read(&std::fs::read(&a[2]).unwrap()).unwrap();
            for (n, s) in &w.sheets { println!("[{n}] freeze={:?}", s.freeze); let (rows, cols) = s.dims(); for r in 0..rows { for c in 0..cols { if !s.raw(r, c).is_empty() { println!("{}{}\t{}", omnicel_core::col_name(c), r + 1, s.raw(r, c)); } } } } }
        Some("enc") => { let f = a[2].trim_start_matches('='); match omnicel_core::xls::encode_for_test(f) { Some(v) => println!("{:02x}{:02x}{}", v.len() & 255, v.len() >> 8, v.iter().map(|b| format!("{b:02x}")).collect::<String>()), None => println!("NONE") } }
        Some("convert") => { let ext = |p: &str| p.rsplit('.').next().unwrap_or("").to_lowercase(); let w = omnicel_core::open::load(&ext(&a[2]), &std::fs::read(&a[2]).unwrap()).unwrap_or_else(|e| { eprintln!("error: {e}"); std::process::exit(1) });
            let (b, warn) = omnicel_core::open::save(&ext(&a[3]), &w).unwrap_or_else(|e| { eprintln!("error: {e}"); std::process::exit(1) }); std::fs::write(&a[3], b).unwrap(); for x in warn { eprintln!("warning: {x}"); } }
        _ => eprintln!("usage: xlsx_tool demo|dump|demo-xls|dump-xls FILE | convert IN OUT"),
    }
}
