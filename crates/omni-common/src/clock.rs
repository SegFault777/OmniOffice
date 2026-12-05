// SPDX-License-Identifier: GPL-3.0-only
//! Local date and time (for "insert date/time" and similar), in several formats.
use chrono::{Datelike, Local, Timelike};
/// Local date/time parts: (year, month, day, weekday 0=Monday..6=Sunday, hour, minute).
pub fn now() -> (i32, u32, u32, u32, u32, u32) { let n = Local::now(); (n.year(), n.month(), n.day(), n.weekday().num_days_from_monday(), n.hour(), n.minute()) }
const KO_DAYS: [&str; 7] = ["월요일", "화요일", "수요일", "목요일", "금요일", "토요일", "일요일"];
const EN_MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
/// Formats a moment: "iso" 2026-11-25, "ko" 2026년 11월 25일, "kolong" 2026년 11월 25일 수요일, "dots" 2026. 11. 25., "en" November 25, 2026,
/// "time24" 15:07, "time12" 3:07 PM, "ktime" 오후 3시 7분, "stamp" 2026-11-25 15:07.
pub fn format(kind: &str, p: (i32, u32, u32, u32, u32, u32)) -> String {
    let (y, m, d, wd, h, mi) = p; let h12 = if h % 12 == 0 { 12 } else { h % 12 };
    match kind {
        "iso" => format!("{y:04}-{m:02}-{d:02}"), "ko" => format!("{y}년 {m}월 {d}일"), "kolong" => format!("{y}년 {m}월 {d}일 {}", KO_DAYS[(wd % 7) as usize]), "dots" => format!("{y}. {m}. {d}."),
        "en" => format!("{} {d}, {y}", EN_MONTHS[((m + 11) % 12) as usize]), "time24" => format!("{h:02}:{mi:02}"), "time12" => format!("{h12}:{mi:02} {}", if h < 12 { "AM" } else { "PM" }),
        "ktime" => format!("{} {h12}시 {mi}분", if h < 12 { "오전" } else { "오후" }), "stamp" => format!("{y:04}-{m:02}-{d:02} {h:02}:{mi:02}"), _ => String::new(),
    }
}
#[cfg(test)]
mod tests { use super::*;
    #[test] fn formats() {
        let p = (2026, 11, 25, 2, 15, 7);
        for (k, want) in [("iso", "2026-11-25"), ("ko", "2026년 11월 25일"), ("kolong", "2026년 11월 25일 수요일"), ("dots", "2026. 11. 25."), ("en", "November 25, 2026"), ("time24", "15:07"), ("time12", "3:07 PM"), ("ktime", "오후 3시 7분"), ("stamp", "2026-11-25 15:07")] { assert_eq!(format(k, p), want, "{k}"); }
        assert_eq!(format("ktime", (2026, 1, 1, 3, 0, 5)), "오전 12시 5분"); assert_eq!(format("time12", (2026, 1, 1, 3, 12, 0)), "12:00 PM"); assert_eq!(format("nope", p), "");
        let n = now(); assert!(n.0 >= 2026 && (1..=12).contains(&n.1) && n.3 < 7);
    }
}
