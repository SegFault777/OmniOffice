// SPDX-License-Identifier: GPL-3.0-only
//! Opening and saving spreadsheets by file extension. Containers are recognised by their content, so a workbook
//! with a "wrong" extension (an .xlsx renamed to .cell or .xls) still opens.
use crate::{ods, xls, xlsx, Sheet, Workbook};
use omni_common::{cfb::Cfb, zipio};

/// (extension, name, can be written)
pub const FORMATS: &[(&str, &str, bool)] = &[
    ("omc", "OmniCel", true), ("xlsx", "Excel workbook", true), ("xls", "Excel 97-2003", true), ("ods", "OpenDocument spreadsheet", true),
    ("cell", "Hancom Cell", true), ("csv", "CSV (values only)", true), ("xlsm", "Excel macro-enabled workbook", false), ("et", "WPS Spreadsheets", false),
];
pub fn is_writable(ext: &str) -> bool { FORMATS.iter().any(|f| f.0 == ext && f.2) }
/// Extensions OmniCel can open.
pub fn read_exts() -> Vec<&'static str> { FORMATS.iter().map(|f| f.0).collect() }
pub fn write_exts() -> Vec<&'static str> { FORMATS.iter().filter(|f| f.2).map(|f| f.0).collect() }

fn proprietary(ext: &str) -> String {
    match ext {
        "cell" => "This .cell file is not an OpenXML or OpenDocument workbook. Hancom Cell 2010 and Nexcel (.nxl) use a proprietary format that cannot be read; in Hancom Cell use Save As > Excel (.xlsx).".into(),
        "et" => "WPS Spreadsheets (.et) uses a proprietary format without a public specification and cannot be read directly; in WPS use Save As > Excel (.xlsx / .xls) or OpenDocument (.ods).".into(),
        _ => format!("Not a spreadsheet file OmniCel can read (.{ext})"),
    }
}
/// Opens a workbook; `ext` is the lower-case extension without the dot.
pub fn load(ext: &str, d: &[u8]) -> Result<Workbook, String> {
    match ext {
        "omc" => Workbook::from_omc(d),
        "csv" => Ok(Workbook { sheets: vec![("Sheet1".into(), Sheet::from_csv(&String::from_utf8_lossy(d)))] }),
        _ => {
            if d.starts_with(b"PK") {
                if zipio::read(d, "xl/workbook.xml").ok().flatten().is_some() { return xlsx::read(d); }
                if zipio::read(d, "content.xml").ok().flatten().is_some() { return ods::read(d); }
            } else if let Ok(c) = Cfb::open(d) { if c.stream("Workbook").is_some() { return xls::read(d); } }
            Err(proprietary(ext))
        }
    }
}
/// Names, data validation and AutoFilters (build 202650a) are kept in .omc and .xlsx only.
fn lost_data_tools(wb: &Workbook, ext: &str) -> Vec<String> {
    let mut w = vec![]; let any = |f: &dyn Fn(&Sheet) -> bool| wb.sheets.iter().any(|s| f(&s.1));
    if any(&|s| !s.names.is_empty()) { w.push(format!("named ranges are not saved in .{ext}{}", if ext == "csv" { "" } else { " (formulas that use them show #NAME?)" })); }
    if any(&|s| !s.validations.is_empty()) { w.push(format!("data validation is not saved in .{ext}")); } if any(&|s| s.filter.is_some()) { w.push(format!("the AutoFilter is not saved in .{ext} (hidden rows stay hidden)")); }
    w
}
/// Serialises a workbook for `ext`; the second value lists things that could not be kept.
pub fn save(ext: &str, wb: &Workbook) -> Result<(Vec<u8>, Vec<String>), String> {
    match ext {
        "xlsx" => Ok((xlsx::write(wb), vec!["charts, conditional formats and cell notes are not kept in .xlsx".into()])),
        "cell" => Ok((xlsx::write(wb), vec!["written with the OpenXML (.xlsx) structure that Hancom Cell 2014+ uses; not tested in Hancom Cell".into()])),
        "xls" => xls::write(wb).map(|(b, mut w)| { w.extend(lost_data_tools(wb, "xls")); (b, w) }), "ods" => ods::write(wb).map(|(b, mut w)| { w.extend(lost_data_tools(wb, "ods")); (b, w) }),
        "csv" => Ok((wb.sheets.first().map_or(String::new(), |s| s.1.to_csv()).into_bytes(), { let mut w = vec!["CSV keeps only the first sheet's values and formulas".to_string()]; w.extend(lost_data_tools(wb, "csv")); w })),
        "omc" => Ok((wb.to_omc(), vec![])),
        "et" => Err("WPS .et cannot be written (proprietary format); save as .xlsx instead".into()),
        _ => Err(format!("cannot save .{ext}")),
    }
}
#[cfg(test)]
mod tests { use super::*;
    fn wb() -> Workbook { let mut s = Sheet::default(); s.set(0, 0, "a"); s.set(1, 0, "2"); s.set(2, 0, "=A2*3"); Workbook { sheets: vec![("S".into(), s)] } }
    #[test] fn data_tools_warnings() { let mut s = Sheet::default(); s.set(0, 0, "1"); s.define_name("N", (0, 0, 0, 0)).unwrap(); s.add_validation((0, 0, 0, 0), crate::data::VKind::Whole, "", ""); s.set_filter((0, 0, 1, 0)).unwrap(); let w = Workbook { sheets: vec![("S".into(), s)] };
        for ext in ["xls", "ods"] { let (_, warn) = save(ext, &w).unwrap(); assert!(warn.iter().any(|x| x.contains("named ranges")) && warn.iter().any(|x| x.contains("validation")) && warn.iter().any(|x| x.contains("AutoFilter")), "{ext}: {warn:?}"); }
        assert!(!save("xlsx", &w).unwrap().1.iter().any(|x| x.contains("named")) && save("omc", &w).unwrap().1.is_empty()); }
    #[test] fn extensions_do_not_decide() {
        for ext in ["xlsx", "xls", "ods", "cell"] { let (b, _) = save(ext, &wb()).unwrap(); for open_as in ["xlsx", "xls", "ods", "cell", "et"] { let w = load(open_as, &b).unwrap(); assert_eq!(w.sheets[0].1.display(2, 0), "6", "{ext} opened as {open_as}"); } }
        assert!(load("cell", b"not a workbook").unwrap_err().contains("Hancom")); assert!(load("et", &[0u8; 600]).unwrap_err().contains("WPS"));
        assert!(save("et", &wb()).is_err()); assert!(is_writable("cell") && !is_writable("et") && read_exts().contains(&"et"));
    }
}
