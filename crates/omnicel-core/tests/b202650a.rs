// SPDX-License-Identifier: GPL-3.0-only
//! Build 202650a: names, validation and AutoFilter written to XLSX (checked by tools/interop_lo.py with openpyxl and LibreOffice).
use omnicel_core::{data::VKind, xlsx, Sheet, Workbook};
#[test] fn write_sample_xlsx() {
    let mut a = Sheet::default(); for (r, row) in [["name", "qty"], ["pen", "3"], ["ink", "8"], ["pad", "12"], ["pen", "20"]].iter().enumerate() { for (c, v) in row.iter().enumerate() { a.set(r as u32, c as u32, v); } }
    a.define_name("Qty", (1, 1, 4, 1)).unwrap(); a.set(7, 0, "=SUM(Qty)"); a.add_validation((1, 1, 4, 1), VKind::Whole, "1", "100"); a.add_validation((1, 0, 4, 0), VKind::List, "pen,ink,pad", "");
    a.set_filter((0, 0, 4, 1)).unwrap(); a.set_filter_criterion(1, ">5").unwrap();
    let bytes = xlsx::write(&Workbook { sheets: vec![("Data".into(), a)] });
    if let Ok(dir) = std::env::var("OMNI_CEL_OUT") { std::fs::create_dir_all(&dir).unwrap(); std::fs::write(format!("{dir}/names.xlsx"), &bytes).unwrap(); }
    assert!(xlsx::read(&bytes).is_ok());
}
