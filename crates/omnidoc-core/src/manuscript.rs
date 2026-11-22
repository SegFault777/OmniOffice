// SPDX-License-Identifier: GPL-3.0-only
//! Korean manuscript paper (wongoji) layout: one character per cell, 20 columns x 10 rows per page by default.
//! Rules implemented: a paragraph starts on a new row with an empty first cell; a space takes a cell (but never
//! starts a row); two lowercase letters/digits share a cell; closing punctuation never starts a row (it is
//! written in the last cell of the previous row). Pictures are skipped, table cells are joined with spaces.
use crate::model::Doc;
pub const COLS: usize = 20;
pub const ROWS: usize = 10;
fn closing(c: char) -> bool { matches!(c, '.' | ',' | '?' | '!' | ')' | ']' | '}' | '"' | '\'' | '…' | ';' | ':' | '」' | '』' | '》' | '〉' | '”' | '’') }
fn pairs(c: char) -> bool { c.is_ascii_lowercase() || c.is_ascii_digit() }
/// Lay the document out on manuscript paper: every row has exactly `cols` cells (empty string = blank cell).
pub fn layout(doc: &Doc, cols: usize) -> Vec<Vec<String>> {
    let cols = cols.max(4); let mut rows: Vec<Vec<String>> = vec![];
    let flush = |rows: &mut Vec<Vec<String>>, cur: &mut Vec<String>| { let mut r = std::mem::take(cur); r.resize(cols, String::new()); rows.push(r); };
    for p in &doc.paras {
        if p.image.is_some() { continue; }
        let text = p.text().replace('\t', " "); let mut cur: Vec<String> = vec![];
        if text.is_empty() { flush(&mut rows, &mut cur); continue; }
        cur.push(String::new()); // indent: empty first cell
        for c in text.chars() {
            if c == ' ' { if cur.is_empty() { continue; } if cur.len() >= cols { flush(&mut rows, &mut cur); continue; } cur.push(String::new()); continue; }
            if pairs(c) { if let Some(l) = cur.last_mut() { let mut it = l.chars(); if let (Some(f), None) = (it.next(), it.next()) { if pairs(f) { l.push(c); continue; } } } }
            if cur.len() >= cols { if closing(c) { if let Some(l) = cur.last_mut() { l.push(c); } continue; } flush(&mut rows, &mut cur); }
            cur.push(c.to_string());
        }
        if !cur.is_empty() { flush(&mut rows, &mut cur); }
    }
    rows
}
/// Number of pages for `rows` rows (at least 1).
pub fn page_count(rows: usize) -> usize { rows.div_ceil(ROWS).max(1) }
#[cfg(test)]
mod tests { use super::*;
    #[test] fn rules() {
        let d = Doc::from_plain("가나 다ab12cd");
        let r = layout(&d, 20); assert_eq!(r.len(), 1); assert_eq!(r[0].len(), 20);
        assert_eq!(&r[0][..8], &["", "가", "나", "", "다", "ab", "12", "cd"]);
        // paragraphs start on a new row, empty paragraph = empty row
        let r = layout(&Doc::from_plain("가\n\n나"), 6); assert_eq!(r.len(), 3); assert!(r[1].iter().all(|c| c.is_empty())); assert_eq!(r[2][1], "나");
        // closing punctuation never starts a row; a space never starts a row
        let r = layout(&Doc::from_plain("가나다라마."), 6); assert_eq!(r.len(), 1); assert_eq!(r[0][5], "마.");
        let r = layout(&Doc::from_plain("가나다라마 바"), 6); assert_eq!(r.len(), 2); assert_eq!(r[1][0], "바");
        assert_eq!(page_count(0), 1); assert_eq!(page_count(10), 1); assert_eq!(page_count(11), 2);
    }
}
