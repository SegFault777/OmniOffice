// SPDX-License-Identifier: GPL-3.0-only
//! Spreadsheet functions beyond the basic set in `lib.rs` (build 202650a): lookup (VLOOKUP HLOOKUP INDEX MATCH CHOOSE), logic and
//! information (IFERROR IFS ISBLANK ISNUMBER ISTEXT ISERROR), text (LEFT RIGHT MID TRIM FIND SEARCH SUBSTITUTE REPT EXACT PROPER VALUE TEXT TEXTJOIN),
//! math (INT MOD POWER SQRT ROUNDUP ROUNDDOWN TRUNC CEILING FLOOR PRODUCT SIGN PI EXP LN LOG LOG10), statistics (STDEV STDEVP VAR VARP LARGE SMALL RANK
//! COUNTBLANK SUMPRODUCT), conditional aggregates (SUMIFS COUNTIFS AVERAGEIF AVERAGEIFS) and dates (TODAY NOW DATE YEAR MONTH DAY WEEKDAY EDATE EOMONTH DAYS DATEDIF).
//! Dates are Excel serial numbers (1900 system, 25569 = 1970-01-01). Booleans are 1 and 0, as everywhere in OmniCel.
use super::{crit_match, num, Value};

/// Days since 1970-01-01 of a civil date (proleptic Gregorian).
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y }; let era = y.div_euclid(400); let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1; let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy; era * 146097 + doe - 719468
}
pub fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468; let era = z.div_euclid(146097); let doe = z - era * 146097; let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400; let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); let mp = (5 * doy + 2) / 153; let d = doy - (153 * mp + 2) / 5 + 1; let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}
pub fn serial_of(y: i64, m: i64, d: i64) -> f64 { // month overflow is normalised like Excel: DATE(2024,14,1) = 2025-02-01
    let (y, m) = (y + (m - 1).div_euclid(12), (m - 1).rem_euclid(12) + 1); (days_from_civil(y, m, 1) + (d - 1) + 25569) as f64
}
pub fn ymd_of(serial: f64) -> (i64, i64, i64) { civil_from_days(serial.floor() as i64 - 25569) }
fn days_in_month(y: i64, m: i64) -> i64 { days_from_civil(y + (m / 12), m % 12 + 1, 1) - days_from_civil(y, m, 1) }

type G<'a> = &'a [Vec<Value>];
fn scalar(g: G, i: usize) -> Option<&Value> { g.get(i).and_then(|v| v.first()) }
fn n(g: G, i: usize) -> Result<f64, Value> { match scalar(g, i) { Some(v) => num(v), None => Err(Value::Err("#VALUE!")) } }
fn n_or(g: G, i: usize, d: f64) -> Result<f64, Value> { if g.len() > i { n(g, i) } else { Ok(d) } }
fn t(g: G, i: usize) -> String { scalar(g, i).map(|v| v.show()).unwrap_or_default() }
fn nums(v: &[Value]) -> Vec<f64> { v.iter().filter_map(|x| if let Value::Num(n) = x { Some(*n) } else { None }).collect() }
fn all_nums(g: G) -> Vec<f64> { g.iter().flat_map(|v| nums(v)).collect() }
fn err(e: &'static str) -> Value { Value::Err(e) }
fn b(x: bool) -> Value { Value::Num(x as u8 as f64) }
fn lc(v: &Value) -> String { v.show().to_lowercase() }
fn same(a: &Value, b: &Value) -> bool { match (a, b) { (Value::Num(x), Value::Num(y)) => x == y, _ => lc(a) == lc(b) } }
fn ord(a: &Value, b: &Value) -> std::cmp::Ordering { match (a, b) { (Value::Num(x), Value::Num(y)) => x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal), (Value::Num(_), _) => std::cmp::Ordering::Less, (_, Value::Num(_)) => std::cmp::Ordering::Greater, _ => lc(a).cmp(&lc(b)) } }

/// Evaluate `f` if it is one of the functions of this module. `shapes` holds (rows, columns) of every argument (1 x 1 for a single value).
pub fn call(f: &str, g: G, shapes: &[(usize, usize)]) -> Option<Value> {
    const NAMES: &[&str] = &["VLOOKUP", "HLOOKUP", "INDEX", "MATCH", "CHOOSE", "ROWS", "COLUMNS", "IFERROR", "IFS", "ISBLANK", "ISNUMBER", "ISTEXT", "ISERROR", "LEFT", "RIGHT", "MID", "TRIM", "FIND", "SEARCH",
        "SUBSTITUTE", "REPT", "EXACT", "PROPER", "VALUE", "TEXT", "TEXTJOIN", "INT", "MOD", "POWER", "SQRT", "ROUNDUP", "ROUNDDOWN", "TRUNC", "CEILING", "FLOOR", "PRODUCT", "SIGN", "PI", "EXP", "LN", "LOG", "LOG10",
        "STDEV", "STDEVP", "VAR", "VARP", "LARGE", "SMALL", "RANK", "COUNTBLANK", "SUMPRODUCT", "SUMIFS", "COUNTIFS", "AVERAGEIF", "AVERAGEIFS", "TODAY", "NOW", "DATE", "YEAR", "MONTH", "DAY", "WEEKDAY", "EDATE", "EOMONTH", "DAYS", "DATEDIF", "TRUE", "FALSE"];
    if !NAMES.contains(&f) { return None; }
    // functions that look at errors themselves
    match f {
        "IFERROR" => return Some(match scalar(g, 0) { Some(Value::Err(_)) | None => scalar(g, 1).cloned().unwrap_or(Value::Text(String::new())), Some(v) => v.clone() }),
        "ISERROR" => return Some(b(matches!(scalar(g, 0), Some(Value::Err(_))))),
        "ISBLANK" => return Some(b(matches!(scalar(g, 0), Some(Value::Text(t)) if t.is_empty()))),
        "ISNUMBER" => return Some(b(matches!(scalar(g, 0), Some(Value::Num(_))))), "ISTEXT" => return Some(b(matches!(scalar(g, 0), Some(Value::Text(t)) if !t.is_empty()))),
        "IFS" => { for p in g.chunks(2) { if p.len() < 2 { break; } match p[0].first().map(num) { Some(Ok(c)) if c != 0. => return Some(p[1].first().cloned().unwrap_or(err("#VALUE!"))), Some(Err(e)) => return Some(e), _ => {} } } return Some(err("#N/A")); }
        "CHOOSE" => { let i = match n(g, 0) { Ok(i) => i as usize, Err(e) => return Some(e) }; return Some(if i >= 1 && i < g.len() { scalar(g, i).cloned().unwrap_or(err("#VALUE!")) } else { err("#VALUE!") }); }
        "TRUE" => return Some(Value::Num(1.)), "FALSE" => return Some(Value::Num(0.)), "PI" => return Some(Value::Num(std::f64::consts::PI)),
        "TODAY" | "NOW" => { let (y, m, d, _, h, mi) = omni_common::clock::now(); let s = serial_of(y as i64, m as i64, d as i64); return Some(Value::Num(if f == "NOW" { s + (h as f64 * 60. + mi as f64) / 1440. } else { s })); }
        _ => {}
    }
    if let Some(e) = g.iter().flatten().find(|v| matches!(v, Value::Err(_))) { return Some(e.clone()); }
    macro_rules! tryn { ($e:expr) => { match $e { Ok(v) => v, Err(e) => return Some(e) } } }
    let shape = |i: usize| shapes.get(i).copied().unwrap_or((1, 1));
    Some(match f {
        // ---------- lookup ----------
        "VLOOKUP" | "HLOOKUP" => {
            let (rows, cols) = shape(1); let tab = g.get(1).cloned().unwrap_or_default(); let key = scalar(g, 0).cloned().unwrap_or(Value::Text(String::new()));
            let idx = tryn!(n(g, 2)) as i64; let exact = !matches!(scalar(g, 3).map(num), None | Some(Ok(1.))) && scalar(g, 3).is_some() && tryn!(n(g, 3)) == 0.;
            let (lines, per) = if f == "VLOOKUP" { (rows, cols) } else { (cols, rows) }; // lines are searched along the first column (VLOOKUP) or row (HLOOKUP)
            if idx < 1 || idx as usize > per { return Some(err("#REF!")); }
            let at = |line: usize, k: usize| if f == "VLOOKUP" { tab[line * cols + k].clone() } else { tab[k * cols + line].clone() };
            let mut hit = None;
            if exact { for l in 0..lines { if same(&at(l, 0), &key) { hit = Some(l); break; } } }
            else { for l in 0..lines { if ord(&at(l, 0), &key) != std::cmp::Ordering::Greater { hit = Some(l); } else { break; } } } // sorted ascending: last entry <= key
            match hit { Some(l) => at(l, idx as usize - 1), None => err("#N/A") }
        }
        "INDEX" => { let (rows, cols) = shape(0); let r = tryn!(n_or(g, 1, 1.)) as i64; let c = tryn!(n_or(g, 2, if rows == 1 { r as f64 } else { 1. })) as i64;
            let (r, c) = if rows == 1 && g.len() == 2 { (1, r) } else { (r, c) };
            if r < 1 || c < 1 || r as usize > rows || c as usize > cols { err("#REF!") } else { g[0][(r as usize - 1) * cols + c as usize - 1].clone() } }
        "MATCH" => { let key = scalar(g, 0).cloned().unwrap_or(Value::Text(String::new())); let ty = tryn!(n_or(g, 2, 1.)); let list = g.get(1).cloned().unwrap_or_default(); let mut hit = None;
            if ty == 0. { hit = list.iter().position(|v| same(v, &key)); } else if ty > 0. { for (i, v) in list.iter().enumerate() { if ord(v, &key) != std::cmp::Ordering::Greater { hit = Some(i); } else { break; } } }
            else { for (i, v) in list.iter().enumerate() { if ord(v, &key) != std::cmp::Ordering::Less { hit = Some(i); } else { break; } } }
            hit.map_or(err("#N/A"), |i| Value::Num(i as f64 + 1.)) }
        "ROWS" => Value::Num(shape(0).0 as f64), "COLUMNS" => Value::Num(shape(0).1 as f64),
        // ---------- text ----------
        "LEFT" | "RIGHT" => { let s: Vec<char> = t(g, 0).chars().collect(); let k = tryn!(n_or(g, 1, 1.)); if k < 0. { return Some(err("#VALUE!")); } let k = (k as usize).min(s.len());
            Value::Text(if f == "LEFT" { s[..k].iter().collect() } else { s[s.len() - k..].iter().collect() }) }
        "MID" => { let s: Vec<char> = t(g, 0).chars().collect(); let (st, len) = (tryn!(n(g, 1)), tryn!(n(g, 2))); if st < 1. || len < 0. { return Some(err("#VALUE!")); } let st = (st as usize - 1).min(s.len()); let en = (st + len as usize).min(s.len()); Value::Text(s[st..en].iter().collect()) }
        "TRIM" => Value::Text(t(g, 0).split_whitespace().collect::<Vec<_>>().join(" ")),
        "FIND" | "SEARCH" => { let (needle, hay) = (t(g, 0), t(g, 1)); let st = tryn!(n_or(g, 2, 1.)); if st < 1. { return Some(err("#VALUE!")); }
            let hay_c: Vec<char> = hay.chars().collect(); let skip = (st as usize - 1).min(hay_c.len()); let rest: String = hay_c[skip..].iter().collect();
            let pos = if f == "FIND" { rest.find(&needle) } else { rest.to_lowercase().find(&needle.to_lowercase()) };
            pos.map_or(err("#VALUE!"), |bytepos| Value::Num((skip + rest[..bytepos].chars().count() + 1) as f64)) }
        "SUBSTITUTE" => { let (s, old, new) = (t(g, 0), t(g, 1), t(g, 2)); if old.is_empty() { Value::Text(s) } else if g.len() > 3 { let which = tryn!(n(g, 3)) as usize; let mut out = String::new(); let mut cnt = 0; let mut rest = s.as_str();
                while let Some(p) = rest.find(&old) { cnt += 1; out.push_str(&rest[..p]); out.push_str(if cnt == which { &new } else { &old }); rest = &rest[p + old.len()..]; } out.push_str(rest); Value::Text(out) } else { Value::Text(s.replace(&old, &new)) } }
        "REPT" => { let k = tryn!(n(g, 1)); if !(0.0..=10000.).contains(&k) { return Some(err("#VALUE!")); } Value::Text(t(g, 0).repeat(k as usize)) }
        "EXACT" => b(t(g, 0) == t(g, 1)),
        "PROPER" => { let mut o = String::new(); let mut up = true; for c in t(g, 0).chars() { if c.is_alphabetic() { if up { o.extend(c.to_uppercase()); } else { o.extend(c.to_lowercase()); } up = false; } else { o.push(c); up = true; } } Value::Text(o) }
        "VALUE" => match scalar(g, 0) { Some(Value::Num(x)) => Value::Num(*x), Some(v) => v.show().trim().replace(',', "").parse::<f64>().map_or(err("#VALUE!"), Value::Num), None => err("#VALUE!") },
        "TEXT" => Value::Text(format_text(tryn!(n(g, 0)), &t(g, 1))),
        "TEXTJOIN" => { let delim = t(g, 0); let skip = tryn!(n(g, 1)) != 0.; Value::Text(g.iter().skip(2).flatten().filter(|v| !(skip && matches!(v, Value::Text(s) if s.is_empty()))).map(|v| v.show()).collect::<Vec<_>>().join(&delim)) }
        // ---------- math ----------
        "INT" => Value::Num(tryn!(n(g, 0)).floor()),
        "MOD" => { let (a, d) = (tryn!(n(g, 0)), tryn!(n(g, 1))); if d == 0. { err("#DIV/0!") } else { Value::Num(a - d * (a / d).floor()) } }
        "POWER" => { let r = tryn!(n(g, 0)).powf(tryn!(n(g, 1))); if r.is_finite() { Value::Num(r) } else { err("#NUM!") } }
        "SQRT" => { let a = tryn!(n(g, 0)); if a < 0. { err("#NUM!") } else { Value::Num(a.sqrt()) } }
        "ROUNDUP" | "ROUNDDOWN" | "TRUNC" => { let (a, d) = (tryn!(n(g, 0)), tryn!(n_or(g, 1, 0.))); let m = 10f64.powi(d as i32); let x = a * m; Value::Num((if f == "ROUNDUP" { x.signum() * x.abs().ceil() } else { x.trunc() }) / m) }
        "CEILING" | "FLOOR" => { let (a, s) = (tryn!(n(g, 0)), tryn!(n_or(g, 1, 1.))); if s == 0. { Value::Num(0.) } else { Value::Num(if f == "CEILING" { (a / s).ceil() * s } else { (a / s).floor() * s }) } }
        "PRODUCT" => Value::Num(all_nums(g).iter().product()), "SIGN" => { let a = tryn!(n(g, 0)); Value::Num(if a > 0. { 1. } else if a < 0. { -1. } else { 0. }) }
        "EXP" => Value::Num(tryn!(n(g, 0)).exp()),
        "LN" | "LOG10" | "LOG" => { let a = tryn!(n(g, 0)); if a <= 0. { return Some(err("#NUM!")); } Value::Num(match f { "LN" => a.ln(), "LOG10" => a.log10(), _ => { let base = tryn!(n_or(g, 1, 10.)); if base <= 0. || base == 1. { return Some(err("#NUM!")); } a.ln() / base.ln() } }) }
        // ---------- statistics ----------
        "STDEV" | "STDEVP" | "VAR" | "VARP" => { let v = all_nums(g); let pop = f.ends_with('P'); let k = v.len(); if k < if pop { 1 } else { 2 } { return Some(err("#DIV/0!")); }
            let mean = v.iter().sum::<f64>() / k as f64; let ss: f64 = v.iter().map(|x| (x - mean).powi(2)).sum(); let var = ss / if pop { k as f64 } else { k as f64 - 1. }; Value::Num(if f.starts_with("STDEV") { var.sqrt() } else { var }) }
        "LARGE" | "SMALL" => { let mut v = nums(g.first().map_or(&[][..], |x| x.as_slice())); let k = tryn!(n(g, 1)) as usize; if k < 1 || k > v.len() { return Some(err("#NUM!")); } v.sort_by(|a, b| a.partial_cmp(b).unwrap()); Value::Num(if f == "SMALL" { v[k - 1] } else { v[v.len() - k] }) }
        "RANK" => { let x = tryn!(n(g, 0)); let v = nums(g.get(1).map_or(&[][..], |x| x.as_slice())); let asc = tryn!(n_or(g, 2, 0.)) != 0.; if !v.contains(&x) { return Some(err("#N/A")); } Value::Num(v.iter().filter(|y| if asc { **y < x } else { **y > x }).count() as f64 + 1.) }
        "COUNTBLANK" => Value::Num(g.iter().flatten().filter(|v| matches!(v, Value::Text(t) if t.is_empty())).count() as f64),
        "SUMPRODUCT" => { let len = g.first().map_or(0, |x| x.len()); if g.iter().any(|x| x.len() != len) { return Some(err("#VALUE!")); }
            Value::Num((0..len).map(|i| g.iter().map(|x| if let Value::Num(n) = x[i] { n } else { 0. }).product::<f64>()).sum()) }
        // ---------- conditional aggregates ----------
        "SUMIFS" | "AVERAGEIFS" | "COUNTIFS" | "AVERAGEIF" => {
            // SUMIFS(sum, r1, c1, r2, c2 ...), AVERAGEIFS likewise, COUNTIFS(r1, c1, ...), AVERAGEIF(range, crit, [avg_range])
            let (sum, pairs): (Option<&Vec<Value>>, Vec<(&Vec<Value>, Value)>) = match f {
                "SUMIFS" | "AVERAGEIFS" => (g.first(), g[1.min(g.len())..].chunks(2).filter(|p| p.len() == 2).map(|p| (&p[0], p[1].first().cloned().unwrap_or(Value::Text(String::new())))).collect()),
                "COUNTIFS" => (None, g.chunks(2).filter(|p| p.len() == 2).map(|p| (&p[0], p[1].first().cloned().unwrap_or(Value::Text(String::new())))).collect()),
                _ => { let Some(r0) = g.first() else { return Some(err("#VALUE!")) }; (g.get(2).or(Some(r0)), vec![(r0, scalar(g, 1).cloned().unwrap_or(Value::Text(String::new())))]) } };
            let len = pairs.first().map_or(0, |p| p.0.len()); if pairs.is_empty() || pairs.iter().any(|p| p.0.len() != len) || sum.map_or(false, |s| s.len() != len) { return Some(err("#VALUE!")); }
            let (mut total, mut cnt) = (0., 0.); for i in 0..len { if pairs.iter().all(|(r, c)| crit_match(&r[i], c)) { cnt += 1.; if let Some(Value::Num(x)) = sum.map(|s| &s[i]) { total += x; } } }
            match f { "SUMIFS" => Value::Num(total), "COUNTIFS" => Value::Num(cnt), _ => if cnt == 0. { err("#DIV/0!") } else { Value::Num(total / cnt) } }
        }
        // ---------- dates ----------
        "DATE" => { let (y, m, d) = (tryn!(n(g, 0)) as i64, tryn!(n(g, 1)) as i64, tryn!(n(g, 2)) as i64); Value::Num(serial_of(if (0..100).contains(&y) { y + 1900 } else { y }, m, d)) }
        "YEAR" => Value::Num(ymd_of(tryn!(n(g, 0))).0 as f64), "MONTH" => Value::Num(ymd_of(tryn!(n(g, 0))).1 as f64), "DAY" => Value::Num(ymd_of(tryn!(n(g, 0))).2 as f64),
        "WEEKDAY" => { let s = tryn!(n(g, 0)).floor() as i64; let ty = tryn!(n_or(g, 1, 1.)) as i64; let sun0 = (s - 25569 + 4).rem_euclid(7); // 1970-01-01 was a Thursday; 0 = Sunday
            Value::Num(match ty { 2 => (sun0 + 6) % 7 + 1, 3 => (sun0 + 6) % 7, _ => sun0 + 1 } as f64) }
        "EDATE" | "EOMONTH" => { let (s, k) = (tryn!(n(g, 0)), tryn!(n(g, 1)) as i64); let (y, m, d) = ymd_of(s); let tot = y * 12 + (m - 1) + k; let (ny, nm) = (tot.div_euclid(12), tot.rem_euclid(12) + 1);
            let dim = days_in_month(ny, nm); Value::Num(serial_of(ny, nm, if f == "EOMONTH" { dim } else { d.min(dim) })) }
        "DAYS" => Value::Num(tryn!(n(g, 0)).floor() - tryn!(n(g, 1)).floor()),
        "DATEDIF" => { let (a, z) = (tryn!(n(g, 0)), tryn!(n(g, 1))); if z < a { return Some(err("#NUM!")); } let ((y1, m1, d1), (y2, m2, d2)) = (ymd_of(a), ymd_of(z));
            let months = (y2 - y1) * 12 + (m2 - m1) - if d2 < d1 { 1 } else { 0 };
            match t(g, 2).to_uppercase().as_str() { "Y" => Value::Num((months / 12) as f64), "M" => Value::Num(months as f64), "D" => Value::Num(z.floor() - a.floor()), _ => err("#VALUE!") } }
        _ => return None,
    })
}

/// `TEXT(x, fmt)` for the usual formats: 0, 0.00, #,##0, #,##0.00, 0%, 0.0%, yyyy-mm-dd, yyyy/mm/dd, yyyy.mm.dd, yy-mm-dd, mm/dd/yyyy, dd/mm/yyyy, d, m.
pub fn format_text(x: f64, fmt: &str) -> String {
    let lower = fmt.to_lowercase();
    if lower.contains('y') || lower.contains('d') && lower.contains('m') {
        let (y, m, d) = ymd_of(x); let mut o = String::new(); let cs: Vec<char> = lower.chars().collect(); let mut i = 0;
        while i < cs.len() { let c = cs[i]; let mut j = i; while j < cs.len() && cs[j] == c { j += 1; } let k = j - i;
            match c { 'y' => o.push_str(&if k >= 4 { format!("{y:04}") } else { format!("{:02}", y.rem_euclid(100)) }), 'm' => o.push_str(&if k >= 2 { format!("{m:02}") } else { m.to_string() }), 'd' => o.push_str(&if k >= 2 { format!("{d:02}") } else { d.to_string() }), _ => o.extend(std::iter::repeat(c).take(k)) } i = j; }
        return o;
    }
    let pct = fmt.contains('%'); let v = if pct { x * 100. } else { x }; let dec = fmt.split_once('.').map_or(0, |(_, r)| r.chars().take_while(|c| *c == '0' || *c == '#').count());
    let body = format!("{:.*}", dec, v.abs()); let (ip, fp) = body.split_once('.').map_or((body.clone(), String::new()), |(a, b)| (a.to_string(), b.to_string()));
    let ip = if fmt.contains(',') { let mut o = String::new(); for (i, ch) in ip.chars().enumerate() { if i > 0 && (ip.len() - i) % 3 == 0 { o.push(','); } o.push(ch); } o } else { ip };
    let min_int = fmt.split('.').next().unwrap_or("").chars().filter(|c| *c == '0').count(); let ip = format!("{}{}", "0".repeat(min_int.saturating_sub(ip.chars().filter(|c| *c != ',').count())), ip);
    format!("{}{}{}{}", if v < 0. && body.chars().any(|c| c != '0' && c != '.') { "-" } else { "" }, ip, if dec > 0 { format!(".{fp}") } else { String::new() }, if pct { "%" } else { "" })
}

#[cfg(test)]
mod tests {
    use super::*; use crate::Sheet;
    fn sheet() -> Sheet { let mut s = Sheet::default();
        for (r, row) in [["id", "name", "qty"], ["10", "pen", "3"], ["20", "ink", "5"], ["30", "pad", "7"]].iter().enumerate() { for (c, v) in row.iter().enumerate() { s.set(r as u32, c as u32, v); } } s }
    fn ev(s: &mut Sheet, f: &str) -> String { s.set(20, 20, f); s.eval(20, 20).show() }
    #[test] fn lookups() { let mut s = sheet();
        assert_eq!(ev(&mut s, "=VLOOKUP(20,A2:C4,2,0)"), "ink"); assert_eq!(ev(&mut s, "=VLOOKUP(25,A2:C4,3)"), "5"); assert_eq!(ev(&mut s, "=VLOOKUP(99,A2:C4,2,0)"), "#N/A"); assert_eq!(ev(&mut s, "=VLOOKUP(20,A2:C4,9,0)"), "#REF!");
        assert_eq!(ev(&mut s, "=HLOOKUP(\"qty\",A1:C4,3,0)"), "5"); assert_eq!(ev(&mut s, "=INDEX(A1:C4,3,2)"), "ink"); assert_eq!(ev(&mut s, "=INDEX(B2:B4,3)"), "pad"); assert_eq!(ev(&mut s, "=MATCH(\"pad\",B2:B4,0)"), "3");
        assert_eq!(ev(&mut s, "=MATCH(25,A2:A4,1)"), "2"); assert_eq!(ev(&mut s, "=CHOOSE(2,\"a\",\"b\",\"c\")"), "b"); assert_eq!(ev(&mut s, "=ROWS(A1:C4)*10+COLUMNS(A1:C4)"), "43"); }
    #[test] fn logic_and_text() { let mut s = sheet();
        assert_eq!(ev(&mut s, "=IFERROR(1/0,\"x\")"), "x"); assert_eq!(ev(&mut s, "=IFERROR(4,\"x\")"), "4"); assert_eq!(ev(&mut s, "=IFS(A2>50,\"big\",A2>5,\"mid\")"), "mid"); assert_eq!(ev(&mut s, "=ISNUMBER(A2)+ISTEXT(B2)+ISBLANK(Z9)"), "3");
        assert_eq!(ev(&mut s, "=LEFT(\"한글 test\",2)&RIGHT(\"abcdef\",2)&MID(\"abcdef\",2,3)"), "한글efbcd");
        assert_eq!(ev(&mut s, "=TRIM(\"  a   b  \")"), "a b"); assert_eq!(ev(&mut s, "=FIND(\"c\",\"abcabc\",4)"), "6"); assert_eq!(ev(&mut s, "=SEARCH(\"B\",\"abc\")"), "2"); assert_eq!(ev(&mut s, "=SUBSTITUTE(\"aaa\",\"a\",\"b\",2)"), "aba");
        assert_eq!(ev(&mut s, "=PROPER(\"hello wORLD\")"), "Hello World"); assert_eq!(ev(&mut s, "=VALUE(\"1,234.5\")"), "1234.5"); assert_eq!(ev(&mut s, "=REPT(\"ab\",3)"), "ababab"); assert_eq!(ev(&mut s, "=EXACT(\"a\",\"A\")"), "0");
        assert_eq!(ev(&mut s, "=TEXT(1234.567,\"#,##0.00\")"), "1,234.57"); assert_eq!(ev(&mut s, "=TEXT(0.256,\"0.0%\")"), "25.6%"); assert_eq!(ev(&mut s, "=TEXTJOIN(\"-\",1,B2:B4)"), "pen-ink-pad"); }
    #[test] fn math_and_stats() { let mut s = sheet();
        for (f, w) in [("=INT(-1.5)", "-2"), ("=MOD(-7,3)", "2"), ("=POWER(2,10)", "1024"), ("=SQRT(-1)", "#NUM!"), ("=ROUNDUP(1.21,1)", "1.3"), ("=ROUNDDOWN(-1.29,1)", "-1.2"), ("=CEILING(7,5)", "10"), ("=FLOOR(7,5)", "5"),
            ("=PRODUCT(A2:A3)", "200"), ("=LOG(8,2)", "3"), ("=LOG10(1000)", "3"), ("=LARGE(A2:A4,2)", "20"), ("=SMALL(A2:A4,1)", "10"), ("=RANK(30,A2:A4)", "1"), ("=COUNTBLANK(A1:D1)", "1"),
            ("=SUMPRODUCT(A2:A4,C2:C4)", "340"), ("=VARP(A2:A4)", "66.66666666666667"), ("=STDEV(A2:A4)", "10")] { assert_eq!(ev(&mut s, f), w, "{f}"); } }
    #[test] fn conditional_aggregates() { let mut s = sheet(); s.set(1, 3, "x"); s.set(2, 3, "y"); s.set(3, 3, "x");
        assert_eq!(ev(&mut s, "=SUMIFS(C2:C4,D2:D4,\"x\",A2:A4,\">10\")"), "7"); assert_eq!(ev(&mut s, "=COUNTIFS(D2:D4,\"x\",C2:C4,\">3\")"), "1"); assert_eq!(ev(&mut s, "=AVERAGEIF(D2:D4,\"x\",C2:C4)"), "5"); assert_eq!(ev(&mut s, "=AVERAGEIFS(C2:C4,D2:D4,\"z\")"), "#DIV/0!"); }
    #[test] fn dates() { let mut s = sheet();
        assert_eq!(ev(&mut s, "=DATE(2023,3,15)"), "45000"); assert_eq!(ev(&mut s, "=YEAR(45000)*10000+MONTH(45000)*100+DAY(45000)"), "20230315"); assert_eq!(ev(&mut s, "=DATE(2024,14,1)"), ev(&mut s, "=DATE(2025,2,1)"));
        assert_eq!(ev(&mut s, "=WEEKDAY(45000)"), "4"); assert_eq!(ev(&mut s, "=WEEKDAY(45000,2)"), "3"); assert_eq!(ev(&mut s, "=EDATE(DATE(2024,1,31),1)"), ev(&mut s, "=DATE(2024,2,29)")); assert_eq!(ev(&mut s, "=EOMONTH(DATE(2023,2,10),0)"), ev(&mut s, "=DATE(2023,2,28)"));
        assert_eq!(ev(&mut s, "=DAYS(DATE(2023,3,15),DATE(2023,3,1))"), "14"); assert_eq!(ev(&mut s, "=DATEDIF(DATE(2020,5,20),DATE(2023,5,19),\"Y\")"), "2"); assert_eq!(ev(&mut s, "=TEXT(45000,\"yyyy-mm-dd\")"), "2023-03-15");
        assert!(matches!(ev(&mut s, "=TODAY()").parse::<f64>(), Ok(x) if x > 46000.)); }
    #[test] fn civil_round_trip() { for z in [-800000i64, -1, 0, 25569, 60000] { let (y, m, d) = civil_from_days(z); assert_eq!(days_from_civil(y, m, d), z); } }
}
