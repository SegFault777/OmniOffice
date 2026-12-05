// SPDX-License-Identifier: GPL-3.0-only
//! Interop helper used by tools/interop_*.py: `doc_tool text FILE` prints the text, `dump FILE` the structure, `convert IN OUT` converts between formats (by extension).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() == 4 && a[1] == "convert" {
        let ext = |p: &str| p.rsplit('.').next().unwrap_or("").to_lowercase(); let d = std::fs::read(&a[2]).expect("cannot read file");
        let doc = omnidoc_core::formats::load(&ext(&a[2]), &d).unwrap_or_else(|e| { eprintln!("error: {e}"); std::process::exit(1) });
        std::fs::write(&a[3], omnidoc_core::formats::save(&ext(&a[3]), &doc).unwrap_or_else(|e| { eprintln!("error: {e}"); std::process::exit(1) })).unwrap(); return;
    }
    if a.len() < 3 || !matches!(a[1].as_str(), "text" | "dump") { eprintln!("usage: doc_tool text|dump FILE"); std::process::exit(2); }
    let ext = a[2].rsplit('.').next().unwrap_or("").to_lowercase(); let d = std::fs::read(&a[2]).expect("cannot read file");
    match omnidoc_core::formats::load(&ext, &d) {
        Ok(doc) if a[1] == "dump" => { println!("page={}x{}mm margin={} header={:?} footer={:?}", doc.page.w_mm, doc.page.h_mm, doc.page.margin_mm, doc.header, doc.footer);
            for p in &doc.paras { println!("{:?} table={} {}", p.style, p.table, p.runs.iter().map(|r| format!("[{}{}{}{}{}{}|{}]", if r.bold { "b" } else { "" }, if r.italic { "i" } else { "" }, r.size.map_or(String::new(), |s| format!("s{s}")), r.color.map_or(String::new(), |c| format!("c{c:06X}")), r.link.as_ref().map_or(String::new(), |l| format!("L={l}")), "", r.text)).collect::<String>()); } }
        Ok(doc) => print!("{}", doc.plain()), Err(e) => { eprintln!("error: {e}"); std::process::exit(1); } }
}
