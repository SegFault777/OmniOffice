// SPDX-License-Identifier: GPL-3.0-only
//! XLSX (Office Open XML spreadsheet) reader and writer. Supports sheets, shared strings, formulas (including shared
//! formulas), number formats, bold, font colour, fill, alignment, column widths, hidden rows and frozen panes.
//! Charts, merged cells and conditional formatting are not written; dates are shown through the Date number format.
use crate::*;
use omni_common::xml::{self, attr, esc, Ev};
use std::collections::HashMap;

fn numfmt_id(n: NumFmt) -> u32 { match n { NumFmt::General => 0, NumFmt::Fixed2 => 2, NumFmt::Percent => 10, NumFmt::Currency => 164, NumFmt::Thousands => 4, NumFmt::Date => 14, NumFmt::Won => 166 } }
fn rgb(v: &str) -> Option<u32> { u32::from_str_radix(v.get(v.len().saturating_sub(6)..)?, 16).ok() }

pub fn write(book: &Workbook) -> Vec<u8> {
    let (mut fonts, mut fills, mut xfs) = (vec![(false, None::<u32>)], Vec::<u32>::new(), vec![CellFmt::default()]);
    for (_, sh) in &book.sheets { for (_, f) in sh.fmts_iter() {
        if !xfs.contains(f) { xfs.push(*f); } if !fonts.contains(&(f.bold, f.color)) { fonts.push((f.bold, f.color)); } if let Some(c) = f.fill { if !fills.contains(&c) { fills.push(c); } } } }
    let mut sst: Vec<String> = vec![]; let mut sst_ix: HashMap<String, usize> = HashMap::new();
    let mut sheets_xml = vec![];
    for (_, sh) in &book.sheets {
        let mut keys: std::collections::BTreeSet<(u32, u32)> = sh.cells_iter().map(|c| *c.0).collect(); keys.extend(sh.fmts_iter().map(|c| *c.0));
        let mut rows: BTreeMap<u32, String> = BTreeMap::new(); for r in &sh.hidden { rows.entry(*r).or_default(); }
        for (r, c) in keys {
            let f = sh.fmt(r, c); let s = if f == CellFmt::default() { String::new() } else { format!(" s=\"{}\"", xfs.iter().position(|x| *x == f).unwrap_or(0)) };
            let cref = format!("{}{}", col_name(c), r + 1); let raw = sh.raw(r, c);
            let cell = if raw.is_empty() { format!("<c r=\"{cref}\"{s}/>") }
                else if let Some(fm) = raw.strip_prefix('=') { match sh.eval(r, c) {
                    Value::Num(n) => format!("<c r=\"{cref}\"{s}><f>{}</f><v>{n}</v></c>", esc(&xlfn(fm))), Value::Text(t) => format!("<c r=\"{cref}\"{s} t=\"str\"><f>{}</f><v>{}</v></c>", esc(&xlfn(fm)), esc(&t)),
                    Value::Err(e) => format!("<c r=\"{cref}\"{s} t=\"e\"><f>{}</f><v>{e}</v></c>", esc(&xlfn(fm))) } }
                else if raw.trim().parse::<f64>().is_ok() { format!("<c r=\"{cref}\"{s}><v>{}</v></c>", raw.trim()) }
                else { let i = *sst_ix.entry(raw.to_string()).or_insert_with(|| { sst.push(raw.to_string()); sst.len() - 1 }); format!("<c r=\"{cref}\"{s} t=\"s\"><v>{i}</v></c>") };
            rows.entry(r).or_default().push_str(&cell);
        }
        let mut x = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetViews><sheetView workbookViewId=\"0\">");
        let (fr, fc) = sh.freeze;
        if fr > 0 || fc > 0 { x.push_str(&format!("<pane{}{} topLeftCell=\"{}{}\" activePane=\"{}\" state=\"frozen\"/>", if fc > 0 { format!(" xSplit=\"{fc}\"") } else { String::new() }, if fr > 0 { format!(" ySplit=\"{fr}\"") } else { String::new() }, col_name(fc), fr + 1, match (fr > 0, fc > 0) { (true, true) => "bottomRight", (true, false) => "bottomLeft", _ => "topRight" })); }
        x.push_str("</sheetView></sheetViews><sheetFormatPr defaultRowHeight=\"15\"/>");
        let widths: Vec<(&u32, &f32)> = sh.col_widths().collect();
        if !widths.is_empty() { x.push_str("<cols>"); for (c, w) in widths { x.push_str(&format!("<col min=\"{0}\" max=\"{0}\" width=\"{1:.2}\" customWidth=\"1\"/>", c + 1, ((w - 5.) / 7.).max(1.))); } x.push_str("</cols>"); }
        x.push_str("<sheetData>"); for (r, cells) in rows { x.push_str(&format!("<row r=\"{}\"{}>{}</row>", r + 1, if sh.hidden.contains(&r) { " hidden=\"1\"" } else { "" }, cells)); }
        x.push_str("</sheetData>"); x.push_str(&auto_filter_xml(sh)); if !sh.merges().is_empty() { x.push_str(&format!("<mergeCells count=\"{}\">", sh.merges().len())); for m in sh.merges() { x.push_str(&format!("<mergeCell ref=\"{}{}:{}{}\"/>", col_name(m.1), m.0 + 1, col_name(m.3), m.2 + 1)); } x.push_str("</mergeCells>"); } x.push_str(&validations_xml(sh)); x.push_str("</worksheet>"); sheets_xml.push(x);
    }
    let mut st = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><numFmts count=\"2\"><numFmt numFmtId=\"164\" formatCode=\"&quot;$&quot;#,##0.00\"/><numFmt numFmtId=\"166\" formatCode=\"&quot;â©&quot;#,##0\"/></numFmts>");
    st.push_str(&format!("<fonts count=\"{}\">", fonts.len())); for (b, c) in &fonts { st.push_str(&format!("<font>{}<sz val=\"11\"/>{}<name val=\"Calibri\"/></font>", if *b { "<b/>" } else { "" }, c.map_or(String::new(), |c| format!("<color rgb=\"FF{c:06X}\"/>")))); } st.push_str("</fonts>");
    st.push_str(&format!("<fills count=\"{}\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill>", fills.len() + 2)); for c in &fills { st.push_str(&format!("<fill><patternFill patternType=\"solid\"><fgColor rgb=\"FF{c:06X}\"/><bgColor indexed=\"64\"/></patternFill></fill>")); } st.push_str("</fills>");
    st.push_str("<borders count=\"1\"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs>");
    st.push_str(&format!("<cellXfs count=\"{}\">", xfs.len()));
    for f in &xfs { let fi = fonts.iter().position(|x| *x == (f.bold, f.color)).unwrap_or(0); let fl = f.fill.and_then(|c| fills.iter().position(|x| *x == c)).map_or(0, |p| p + 2);
        st.push_str(&format!("<xf numFmtId=\"{}\" fontId=\"{fi}\" fillId=\"{fl}\" borderId=\"0\" xfId=\"0\" applyNumberFormat=\"1\" applyFont=\"1\" applyFill=\"1\"{}>{}</xf>", numfmt_id(f.num), if f.align > 0 { " applyAlignment=\"1\"" } else { "" },
            match f.align { 1 => "<alignment horizontal=\"left\"/>", 2 => "<alignment horizontal=\"center\"/>", 3 => "<alignment horizontal=\"right\"/>", _ => "" })); }
    st.push_str("</cellXfs><cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles></styleSheet>");
    let mut ct = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/><Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/><Override PartName=\"/xl/sharedStrings.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml\"/>");
    let mut wb = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><sheets>");
    let mut rels = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">");
    for (i, (name, _)) in book.sheets.iter().enumerate() {
        let safe: String = name.chars().filter(|c| !"[]:*?/\\".contains(*c)).take(31).collect();
        ct.push_str(&format!("<Override PartName=\"/xl/worksheets/sheet{0}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>", i + 1));
        wb.push_str(&format!("<sheet name=\"{}\" sheetId=\"{}\" r:id=\"rId{}\"/>", esc(if safe.is_empty() { "Sheet" } else { &safe }), i + 1, i + 1));
        rels.push_str(&format!("<Relationship Id=\"rId{0}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet{0}.xml\"/>", i + 1));
    }
    let n = book.sheets.len(); ct.push_str("</Types>"); wb.push_str("</sheets>"); wb.push_str(&defined_names_xml(book)); wb.push_str("</workbook>");
    rels.push_str(&format!("<Relationship Id=\"rId{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/><Relationship Id=\"rId{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings\" Target=\"sharedStrings.xml\"/></Relationships>", n + 1, n + 2));
    let ss = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><sst xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" count=\"{0}\" uniqueCount=\"{0}\">{1}</sst>", sst.len(), sst.iter().map(|s| format!("<si><t xml:space=\"preserve\">{}</t></si>", esc(s))).collect::<String>());
    let mut z = zipio::Writer::new();
    z.add("[Content_Types].xml", ct.as_bytes());
    z.add("_rels/.rels", b"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>");
    z.add("xl/workbook.xml", wb.as_bytes()); z.add("xl/_rels/workbook.xml.rels", rels.as_bytes()); z.add("xl/styles.xml", st.as_bytes()); z.add("xl/sharedStrings.xml", ss.as_bytes());
    for (i, x) in sheets_xml.iter().enumerate() { z.add(&format!("xl/worksheets/sheet{}.xml", i + 1), x.as_bytes()); }
    z.finish()
}

pub(crate) fn num_from(id: u32, code: Option<&String>) -> NumFmt {
    match id { 0 => return NumFmt::General, 2 => return NumFmt::Fixed2, 3 | 4 => return NumFmt::Thousands, 9 | 10 => return NumFmt::Percent, 5..=8 | 37..=44 => return NumFmt::Currency, 14..=17 | 22 | 45..=47 => return NumFmt::Date, _ => {} }
    let c = code.map(|c| c.to_lowercase()).unwrap_or_default();
    if c.contains('y') || (c.contains('d') && c.contains('m')) { NumFmt::Date } else if c.contains('%') { NumFmt::Percent } else if c.contains('₩') { NumFmt::Won } else if c.contains(['$', '€', '¥', '£']) { NumFmt::Currency }
    else if c.contains("#,##0") { NumFmt::Thousands } else if c.contains("0.00") { NumFmt::Fixed2 } else { NumFmt::General }
}
fn parse_styles(x: &str) -> Vec<CellFmt> {
    let (mut codes, mut fonts, mut fills, mut xfs) = (HashMap::<u32, String>::new(), Vec::<(bool, Option<u32>)>::new(), Vec::<Option<u32>>::new(), Vec::<(u32, usize, usize, u8)>::new());
    let (mut sec, mut cf, mut cfill, mut solid) = ("", (false, None::<u32>), None::<u32>, false);
    for ev in xml::parse(x) { match ev {
        Ev::Start(n, a) => match n.as_str() {
            "numFmt" => { if let (Some(i), Some(c)) = (attr(&a, "numFmtId").and_then(|v| v.parse().ok()), attr(&a, "formatCode")) { codes.insert(i, c.to_string()); } }
            "fonts" => sec = "fonts", "fills" => sec = "fills", "cellXfs" => sec = "xfs", "cellStyleXfs" => sec = "",
            "font" if sec == "fonts" => cf = (false, None), "b" if sec == "fonts" => cf.0 = !matches!(attr(&a, "val"), Some("0") | Some("false")), "color" if sec == "fonts" => if let Some(c) = attr(&a, "rgb").and_then(rgb) { cf.1 = Some(c); },
            "fill" if sec == "fills" => { cfill = None; solid = false; } "patternFill" if sec == "fills" => solid = attr(&a, "patternType") == Some("solid"), "fgColor" if sec == "fills" && solid => cfill = attr(&a, "rgb").and_then(rgb),
            "xf" if sec == "xfs" => xfs.push((attr(&a, "numFmtId").and_then(|v| v.parse().ok()).unwrap_or(0), attr(&a, "fontId").and_then(|v| v.parse().ok()).unwrap_or(0), attr(&a, "fillId").and_then(|v| v.parse().ok()).unwrap_or(0), 0)),
            "alignment" if sec == "xfs" => if let Some(l) = xfs.last_mut() { l.3 = match attr(&a, "horizontal") { Some("left") => 1, Some("center") => 2, Some("right") => 3, _ => 0 }; },
            _ => {} },
        Ev::End(n) => match n.as_str() { "font" if sec == "fonts" => fonts.push(cf), "fill" if sec == "fills" => fills.push(cfill), "fonts" | "fills" | "cellXfs" => sec = "", _ => {} },
        _ => {} } }
    xfs.iter().map(|(nf, fi, fl, al)| { let f = fonts.get(*fi).copied().unwrap_or((false, None)); CellFmt { bold: f.0, color: f.1, fill: fills.get(*fl).copied().flatten(), align: *al, num: num_from(*nf, codes.get(nf)) } }).collect()
}
fn parse_shared(x: &str) -> Vec<String> {
    let (mut v, mut cur, mut in_si, mut in_t, mut skip) = (vec![], String::new(), false, false, 0);
    for ev in xml::parse(x) { match ev { Ev::Start(n, _) => match n.as_str() { "si" => { in_si = true; cur.clear(); } "rPh" => skip += 1, "t" if in_si && skip == 0 => in_t = true, _ => {} },
        Ev::End(n) => match n.as_str() { "t" => in_t = false, "rPh" => skip -= 1, "si" => { v.push(std::mem::take(&mut cur)); in_si = false; } _ => {} }, Ev::Text(t) => if in_t { cur.push_str(&t); } } }
    v
}
fn parse_sheet(x: &str, sst: &[String], xfs: &[CellFmt]) -> Sheet {
    let mut s = Sheet::default(); let mut masters: HashMap<String, (String, (u32, u32))> = HashMap::new();
    let (mut pos, mut t, mut st, mut v, mut f, mut ft, mut fsi) = ((0u32, 0u32), String::new(), 0usize, String::new(), String::new(), String::new(), String::new());
    let (mut in_v, mut in_f, mut in_is, mut in_t, mut has_f) = (false, false, false, false, false);
    for ev in xml::parse(x) { match ev {
        Ev::Start(n, a) => match n.as_str() {
            "c" => { pos = attr(&a, "r").and_then(parse_ref).unwrap_or(pos); t = attr(&a, "t").unwrap_or("n").to_string(); st = attr(&a, "s").and_then(|x| x.parse().ok()).unwrap_or(0); v.clear(); f.clear(); ft.clear(); fsi.clear(); has_f = false; }
            "f" => { in_f = true; has_f = true; ft = attr(&a, "t").unwrap_or("").into(); fsi = attr(&a, "si").unwrap_or("").into(); }
            "v" => in_v = true, "is" => in_is = true, "t" if in_is => in_t = true,
            "row" => if matches!(attr(&a, "hidden"), Some("1") | Some("true")) { if let Some(r) = attr(&a, "r").and_then(|r| r.parse::<u32>().ok()) { s.hidden.insert(r - 1); } },
            "col" => { let (mn, mx, w) = (attr(&a, "min").and_then(|v| v.parse::<u32>().ok()), attr(&a, "max").and_then(|v| v.parse::<u32>().ok()), attr(&a, "width").and_then(|v| v.parse::<f32>().ok()));
                if let (Some(mn), Some(mx), Some(w)) = (mn, mx, w) { for k in mn..=mx.min(mn + 200) { s.set_col_width(k - 1, w * 7. + 5.); } } }
            "mergeCell" => if let Some((a1, b1)) = attr(&a, "ref").and_then(|r| r.split_once(':')) { if let (Some(p), Some(q)) = (parse_ref(a1), parse_ref(b1)) { let mut m = s.merges().to_vec(); m.push((p.0, p.1, q.0, q.1)); s.set_merges(m); } },
            "pane" => if attr(&a, "state") == Some("frozen") { s.freeze = (attr(&a, "ySplit").and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.) as u32, attr(&a, "xSplit").and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.) as u32); },
            _ => {} },
        Ev::Text(tx) => { if in_v { v.push_str(&tx); } else if in_f { f.push_str(&tx); } else if in_t { v.push_str(&tx); } }
        Ev::End(n) => match n.as_str() {
            "v" => in_v = false, "f" => in_f = false, "is" => in_is = false, "t" => in_t = false,
            "c" => {
                let raw = if has_f {
                    let f2 = f.replace("_xlfn.", "").replace("_xlws.", "");
                    if ft == "shared" && f2.is_empty() { masters.get(&fsi).map(|(m, (mr, mc))| shift_formula(&format!("={m}"), pos.0 as i32 - *mr as i32, pos.1 as i32 - *mc as i32)).unwrap_or_default() }
                    else { if ft == "shared" { masters.insert(fsi.clone(), (f2.clone(), pos)); } format!("={f2}") }
                } else { match t.as_str() { "s" => v.trim().parse::<usize>().ok().and_then(|i| sst.get(i)).cloned().unwrap_or_default(), "b" => if v.trim() == "1" { "1".into() } else { "0".into() }, _ => v.clone() } };
                s.set(pos.0, pos.1, &raw);
                if let Some(fm) = xfs.get(st) { if *fm != CellFmt::default() { s.fmts.insert(pos, *fm); } }
            }
            _ => {} } } }
    s
}
pub fn read(d: &[u8]) -> Result<Workbook, String> {
    let rd = |n: &str| zipio::read(d, n).ok().flatten().map(|b| String::from_utf8_lossy(&b).into_owned());
    let wb = rd("xl/workbook.xml").ok_or("XLSX: xl/workbook.xml missing")?;
    let rels: HashMap<String, String> = rd("xl/_rels/workbook.xml.rels").map(|x| xml::parse(&x).into_iter().filter_map(|e| match e { Ev::Start(n, a) if n == "Relationship" => Some((attr(&a, "Id")?.to_string(), attr(&a, "Target")?.to_string())), _ => None }).collect()).unwrap_or_default();
    let sst = rd("xl/sharedStrings.xml").map(|x| parse_shared(&x)).unwrap_or_default(); let xfs = rd("xl/styles.xml").map(|x| parse_styles(&x)).unwrap_or_default();
    let mut sheets = vec![];
    for ev in xml::parse(&wb) { if let Ev::Start(n, a) = ev { if n == "sheet" {
        let (name, id) = (attr(&a, "name").unwrap_or("Sheet").to_string(), attr(&a, "id").unwrap_or(""));
        if let Some(t) = rels.get(id) { let path = if let Some(p) = t.strip_prefix('/') { p.to_string() } else { format!("xl/{t}") };
            if let Some(x) = rd(&path) { let mut sh = parse_sheet(&x, &sst, &xfs); parse_extras(&x, &mut sh); sheets.push((name, sh)); } } } } }
    read_defined_names(&wb, &mut sheets);
    if sheets.is_empty() { return Err("XLSX: no readable worksheets".into()); } Ok(Workbook { sheets })
}
#[cfg(test)]
mod tests { use super::*;
    fn demo() -> Workbook {
        let mut a = Sheet::default(); for (r, row) in [["Item", "Qty", "Price", "Total"], ["Pen", "3", "1.5", "=B2*C2"], ["사과 & <pear>", "2", "0.25", "=B3*C3"], ["Sum", "=SUM(B2:B3)", "", "=SUM(D2:D3)"]].iter().enumerate() { for (c, v) in row.iter().enumerate() { a.set(r as u32, c as u32, v); } }
        a.update_fmt(0, 0, 0, 3, |f| { f.bold = true; f.fill = Some(0xD9EAD3); f.align = 2; }); a.update_fmt(1, 2, 2, 3, |f| f.num = NumFmt::Currency); a.update_fmt(3, 1, 3, 1, |f| { f.color = Some(0xC00000); f.num = NumFmt::Percent; });
        a.set_col_width(0, 150.); a.hidden.insert(2); a.freeze = (1, 1); a.set(5, 0, "45000"); a.update_fmt(5, 0, 5, 0, |f| f.num = NumFmt::Date);
        let mut b = Sheet::default(); b.set(0, 0, "second"); Workbook { sheets: vec![("Data".into(), a), ("Notes".into(), b)] }
    }
    #[test] fn roundtrip() {
        let w = demo(); let back = read(&write(&w)).unwrap(); assert_eq!(back.sheets.iter().map(|s| s.0.as_str()).collect::<Vec<_>>(), ["Data", "Notes"]);
        let (x, y) = (&w.sheets[0].1, &back.sheets[0].1);
        for r in 0..6 { for c in 0..4 { assert_eq!(x.raw(r, c), y.raw(r, c), "{r},{c}"); assert_eq!(x.fmt(r, c), y.fmt(r, c), "fmt {r},{c}"); } }
        assert_eq!((y.freeze, y.hidden.iter().copied().collect::<Vec<_>>(), y.col_width(0).round()), ((1, 1), vec![2], 150.)); assert_eq!(y.display(5, 0), "2023-03-15"); assert_eq!(back.sheets[1].1.raw(0, 0), "second");
    }
    #[test] fn reads_shared_formulas_and_styles() {
        let mut z = zipio::Writer::new();
        z.add("xl/workbook.xml", b"<workbook xmlns=\"m\" xmlns:r=\"r\"><sheets><sheet name=\"S\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>");
        z.add("xl/_rels/workbook.xml.rels", b"<Relationships><Relationship Id=\"rId1\" Type=\"x\" Target=\"worksheets/sheet1.xml\"/></Relationships>");
        z.add("xl/sharedStrings.xml", b"<sst><si><t>Name</t></si><si><r><t>Ri</t></r><r><t>ch</t></r><rPh><t>skip</t></rPh></si></sst>");
        z.add("xl/styles.xml", b"<styleSheet><numFmts><numFmt numFmtId=\"165\" formatCode=\"#,##0.00 &quot;\xe2\x82\xa9&quot;\"/></numFmts><fonts><font><sz val=\"11\"/></font><font><b/><color rgb=\"FF112233\"/></font></fonts><fills><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill><fill><patternFill patternType=\"solid\"><fgColor rgb=\"FFFFFF00\"/></patternFill></fill></fills><cellStyleXfs><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\"/></cellStyleXfs><cellXfs><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\"/><xf numFmtId=\"165\" fontId=\"1\" fillId=\"2\"><alignment horizontal=\"right\"/></xf><xf numFmtId=\"9\" fontId=\"0\" fillId=\"0\"/></cellXfs></styleSheet>");
        z.add("xl/worksheets/sheet1.xml", b"<worksheet><sheetData><row r=\"1\"><c r=\"A1\" t=\"s\"><v>0</v></c><c r=\"B1\" t=\"s\"><v>1</v></c><c r=\"C1\" s=\"1\"><v>1234.5</v></c><c r=\"D1\" s=\"2\"><v>0.25</v></c></row><row r=\"2\"><c r=\"A2\"><v>2</v></c><c r=\"B2\"><f t=\"shared\" ref=\"B2:B4\" si=\"0\">A2*2+_xlfn.LEN(\"x\")</f><v>0</v></c><c r=\"C2\" t=\"inlineStr\"><is><t>inline</t></is></c><c r=\"D2\" t=\"b\"><v>1</v></c></row><row r=\"3\"><c r=\"A3\"><v>3</v></c><c r=\"B3\"><f t=\"shared\" si=\"0\"/><v>0</v></c></row></sheetData></worksheet>");
        let w = read(&z.finish()).unwrap(); let s = &w.sheets[0].1;
        assert_eq!((s.raw(0, 0), s.raw(0, 1), s.raw(1, 1), s.raw(2, 1), s.raw(1, 2), s.raw(1, 3)), ("Name", "Rich", "=A2*2+LEN(\"x\")", "=A3*2+LEN(\"x\")", "inline", "1"));
        assert_eq!(s.fmt(0, 2), CellFmt { bold: true, align: 3, num: NumFmt::Won, fill: Some(0xFFFF00), color: Some(0x112233) }); assert_eq!(s.display(0, 3), "25.00%"); assert_eq!(s.display(0, 2), "₩1,235"); // a format with the won sign is the won format (whole won)
        assert_eq!(s.eval(2, 1), Value::Num(7.)); assert!(read(b"nope").is_err());
    }
}

/// Excel stores functions added after 2007 with the prefix `_xlfn.` in the file (the reader strips it); without it Excel shows #NAME?.
fn xlfn(f: &str) -> String {
    const FUTURE: &[&str] = &["CONCAT", "IFS", "TEXTJOIN", "DAYS", "IFNA", "SWITCH", "MAXIFS", "MINIFS", "XLOOKUP"];
    let cs: Vec<char> = f.chars().collect(); let (mut o, mut i, mut q) = (String::new(), 0, false);
    while i < cs.len() {
        if cs[i] == '"' { q = !q; }
        if !q && (cs[i].is_ascii_alphabetic()) && (i == 0 || !(cs[i - 1].is_ascii_alphanumeric() || cs[i - 1] == '.' || cs[i - 1] == '_' || cs[i - 1] == '$')) {
            let mut j = i; while j < cs.len() && (cs[j].is_ascii_alphanumeric() || cs[j] == '.' || cs[j] == '_') { j += 1; }
            let w: String = cs[i..j].iter().collect(); if cs.get(j) == Some(&'(') && FUTURE.contains(&w.to_ascii_uppercase().as_str()) { o.push_str("_xlfn."); }
            o.push_str(&w); i = j; continue; }
        o.push(cs[i]); i += 1;
    }
    o
}
#[cfg(test)]
mod xlfn_tests { use super::xlfn;
    #[test] fn prefixes_only_future_functions() { assert_eq!(xlfn("=IFS(A1>1,CONCAT(\"IFS(\",B1),SUM(A1))+DAYS(A2,A3)"), "=_xlfn.IFS(A1>1,_xlfn.CONCAT(\"IFS(\",B1),SUM(A1))+_xlfn.DAYS(A2,A3)"); assert_eq!(xlfn("=A1+B2"), "=A1+B2"); }
}

// ---------- AutoFilter, data validation and defined names (build 202650a) ----------
fn quote_sheet(n: &str) -> String { format!("'{}'", n.replace('\'', "''")) }
fn abs_range(r: (u32, u32, u32, u32)) -> String { let a = |r: u32, c: u32| format!("${}${}", col_name(c), r + 1); if r.0 == r.2 && r.1 == r.3 { a(r.0, r.1) } else { format!("{}:{}", a(r.0, r.1), a(r.2, r.3)) } }
fn rng(r: (u32, u32, u32, u32)) -> String { Sheet::range_text(r) }
fn parse_rng(t: &str) -> Option<(u32, u32, u32, u32)> { let t = t.rsplit('!').next()?; let (a, b) = t.split_once(':').unwrap_or((t, t)); let (p, q) = (parse_ref(a)?, parse_ref(b)?); Some((p.0.min(q.0), p.1.min(q.1), p.0.max(q.0), p.1.max(q.1))) }
fn op_name(op: &str) -> &'static str { match op { "<=" => "lessThanOrEqual", ">=" => "greaterThanOrEqual", "<>" => "notEqual", "<" => "lessThan", ">" => "greaterThan", _ => "equal" } }
fn op_sign(op: &str) -> &'static str { match op { "lessThanOrEqual" => "<=", "greaterThanOrEqual" => ">=", "notEqual" => "<>", "lessThan" => "<", "greaterThan" => ">", _ => "=" } }

fn auto_filter_xml(sh: &Sheet) -> String {
    let Some(f) = &sh.filter else { return String::new() }; let mut o = format!("<autoFilter ref=\"{}\">", rng(f.range));
    for (col, crit) in &f.crit { let t = crit.trim(); let op = ["<=", ">=", "<>", "<", ">", "="].iter().find(|o| t.starts_with(**o)).copied().unwrap_or("="); let val = t.strip_prefix(op).unwrap_or(t).trim();
        o.push_str(&format!("<filterColumn colId=\"{}\"><customFilters><customFilter operator=\"{}\" val=\"{}\"/></customFilters></filterColumn>", col - f.range.1, op_name(op), esc(val))); }
    o + "</autoFilter>"
}
fn validations_xml(sh: &Sheet) -> String {
    if sh.validations.is_empty() { return String::new() } use crate::data::VKind;
    let mut o = format!("<dataValidations count=\"{}\">", sh.validations.len());
    for v in &sh.validations { let ty = match v.kind { VKind::List => "list", VKind::Whole => "whole", VKind::Decimal => "decimal", VKind::TextLen => "textLength" };
        let (op, f1, f2) = match v.kind { VKind::List => (String::new(), format!("\"{}\"", v.p1), String::new()),
            _ => match (v.p1.is_empty(), v.p2.is_empty()) { (false, false) => (String::new(), v.p1.clone(), format!("<formula2>{}</formula2>", esc(&v.p2))), (false, true) => (" operator=\"greaterThanOrEqual\"".into(), v.p1.clone(), String::new()), (true, false) => (" operator=\"lessThanOrEqual\"".into(), v.p2.clone(), String::new()), _ => (String::new(), "0".into(), "<formula2>0</formula2>".into()) } };
        o.push_str(&format!("<dataValidation type=\"{ty}\"{op} allowBlank=\"1\" showErrorMessage=\"1\" sqref=\"{}\"><formula1>{}</formula1>{f2}</dataValidation>", rng(v.range), esc(&f1))); }
    o + "</dataValidations>"
}
fn defined_names_xml(book: &Workbook) -> String {
    let mut o = String::new();
    for (i, (name, sh)) in book.sheets.iter().enumerate() { for (n, r) in &sh.names { o.push_str(&format!("<definedName name=\"{}\" localSheetId=\"{i}\">{}!{}</definedName>", esc(n), esc(&quote_sheet(name)), abs_range(*r))); } }
    if o.is_empty() { o } else { format!("<definedNames>{o}</definedNames>") }
}
/// Second pass over a worksheet: AutoFilter criteria and data validations (formulas are plain text in `formula1` / `formula2`).
fn parse_extras(x: &str, s: &mut Sheet) {
    use crate::data::{VKind, Validation};
    let (mut cur_col, mut vd): (Option<u32>, Option<(Validation, String)>) = (None, None); let mut sink = 0u8; let mut filter_range = None; let mut crits: Vec<(u32, String)> = vec![];
    for ev in xml::parse(x) { match ev {
        Ev::Start(n, a) => match n.as_str() {
            "autoFilter" => filter_range = attr(&a, "ref").and_then(parse_rng), "filterColumn" => cur_col = attr(&a, "colId").and_then(|v| v.parse().ok()),
            "customFilter" => if let Some(c) = cur_col { crits.push((c, format!("{}{}", op_sign(attr(&a, "operator").unwrap_or("equal")), attr(&a, "val").unwrap_or("")))); },
            "filter" => if let (Some(c), Some(v)) = (cur_col, attr(&a, "val")) { if !crits.iter().any(|k| k.0 == c) { crits.push((c, v.to_string())); } },
            "dataValidation" => { let kind = match attr(&a, "type") { Some("list") => Some(VKind::List), Some("whole") => Some(VKind::Whole), Some("decimal") => Some(VKind::Decimal), Some("textLength") => Some(VKind::TextLen), _ => None };
                vd = kind.zip(attr(&a, "sqref").and_then(|r| parse_rng(r.split(' ').next().unwrap_or("")))).map(|(k, r)| (Validation { range: r, kind: k, p1: String::new(), p2: String::new() }, attr(&a, "operator").unwrap_or("between").to_string())); }
            "formula1" => sink = 1, "formula2" => sink = 2, _ => {} },
        Ev::Text(t) => if let Some((v, _)) = vd.as_mut() { match sink { 1 => v.p1.push_str(t.trim()), 2 => v.p2.push_str(t.trim()), _ => {} } },
        Ev::End(n) => match n.as_str() { "formula1" | "formula2" => sink = 0, "filterColumn" => cur_col = None,
            "dataValidation" => if let Some((mut v, op)) = vd.take() { if v.kind == VKind::List { v.p1 = v.p1.trim_matches('"').to_string(); } else if op == "lessThanOrEqual" { v.p2 = std::mem::take(&mut v.p1); } else if op == "greaterThanOrEqual" { v.p2.clear(); }
                s.validations.push(v); }, _ => {} } } }
    if let Some(r) = filter_range { if s.set_filter(r).is_ok() { for (c, k) in crits { let _ = s.set_filter_criterion(c + r.1, &k); } } }
}
fn read_defined_names(wb: &str, sheets: &mut [(String, Sheet)]) {
    let mut cur: Option<(String, Option<usize>)> = None;
    for ev in xml::parse(wb) { match ev {
        Ev::Start(n, a) if n == "definedName" => cur = attr(&a, "name").map(|v| (v.to_string(), attr(&a, "localSheetId").and_then(|x| x.parse().ok()))),
        Ev::Text(t) => if let Some((name, local)) = cur.take() { if let Some(r) = parse_rng(t.trim()) {
            let sheet_name = t.trim().rsplit_once('!').map(|(s, _)| s.trim_matches('\'').replace("''", "'")); let idx = local.or_else(|| sheet_name.and_then(|n| sheets.iter().position(|s| s.0 == n))).unwrap_or(0);
            if let Some(sh) = sheets.get_mut(idx) { let _ = sh.1.define_name(&name, r); } } },
        Ev::End(n) if n == "definedName" => cur = None, _ => {} } }
}
#[cfg(test)]
mod data_tests { use super::*; use crate::data::VKind;
    #[test] fn names_filters_and_validations_round_trip() {
        let mut a = Sheet::default(); for (r, row) in [["name", "qty"], ["pen", "3"], ["ink", "8"], ["pad", "12"]].iter().enumerate() { for (c, v) in row.iter().enumerate() { a.set(r as u32, c as u32, v); } }
        a.define_name("Qty", (1, 1, 3, 1)).unwrap(); a.add_validation((1, 1, 3, 1), VKind::Whole, "1", "100"); a.add_validation((1, 0, 3, 0), VKind::List, "pen,ink,pad", ""); a.add_validation((0, 3, 5, 3), VKind::Decimal, "", "2.5"); a.add_validation((0, 4, 5, 4), VKind::TextLen, "2", "");
        a.set_filter((0, 0, 3, 1)).unwrap(); a.set_filter_criterion(1, ">5").unwrap(); a.set_filter_criterion(0, "ink").unwrap();
        let mut b = Sheet::default(); b.set(0, 0, "x"); b.define_name("Local_B", (0, 0, 0, 0)).unwrap();
        let back = read(&write(&Workbook { sheets: vec![("Data & 'more'".into(), a.clone()), ("B".into(), b)] })).unwrap(); let (x, y) = (&back.sheets[0].1, &back.sheets[1].1);
        assert_eq!(x.names, a.names); assert_eq!(y.names.keys().collect::<Vec<_>>(), vec!["LOCAL_B"]); assert_eq!(x.validations.len(), 4);
        for v in &a.validations { assert!(x.validations.iter().any(|w| w == v), "{v:?} lost: {:?}", x.validations); }
        let f = x.filter.as_ref().expect("filter"); assert_eq!(f.range, (0, 0, 3, 1)); assert_eq!(f.crit.get(&1).map(String::as_str), Some(">5")); assert_eq!(f.crit.get(&0).map(String::as_str), Some("=ink")); assert_eq!(x.hidden, a.hidden);
        assert_eq!(x.eval_sum_named(), 23.); }
}
impl Sheet { #[cfg(test)] fn eval_sum_named(&self) -> f64 { let mut s = self.clone(); s.set(9, 9, "=SUM(Qty)"); if let Value::Num(n) = s.eval(9, 9) { n } else { -1. } } }
