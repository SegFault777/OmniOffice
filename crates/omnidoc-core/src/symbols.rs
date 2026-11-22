// SPDX-License-Identifier: GPL-3.0-only
//! Symbol sets for the "Symbols" panel (special characters), grouped like the usual word processors.
pub const SETS: &[(&str, &str)] = &[
    ("Common", "©®™§¶†‡•…‰′″°№℃℉±×÷"),
    ("CJK punctuation", "「」『』《》〈〉【】〔〕〖〗、。·‥…※〃〜～"),
    ("Arrows", "←→↑↓↔↕⇐⇒⇑⇓⇔↖↗↘↙↩↪➜➤"),
    ("Math", "±×÷≠≈≤≥∞√∑∏∫∂∆∇∈∉∪∩⊂⊃∧∨¬∀∃∴∵∝≡"),
    ("Currency", "₩$€£¥¢₹₽₺฿"),
    ("Greek", "αβγδεζηθικλμνξοπρστυφχψωΑΒΓΔΘΛΞΠΣΦΨΩ"),
    ("Shapes", "■□▲△▼▽◆◇○●◎★☆♠♣♥♦♪♫☎☑☒✓✗"),
    ("Numbers", "①②③④⑤⑥⑦⑧⑨⑩⑪⑫⑬⑭⑮㉠㉡㉢㉣㉤㉥㉦㉧㉨㉩㉪㉫㉬㉭½⅓⅔¼¾⅛⁰¹²³⁴⁵⁶⁷⁸⁹₀₁₂₃₄₅₆₇₈₉"),
];
#[cfg(test)]
mod tests { use super::*;
    #[test] fn sets_are_clean() {
        assert!(SETS.len() >= 8);
        for (name, s) in SETS { let v: Vec<char> = s.chars().collect(); assert!(!name.is_empty() && v.len() >= 8, "{name}");
            for (i, c) in v.iter().enumerate() { assert!(!c.is_control() && !c.is_whitespace(), "{name}: {c:?}"); assert!(!v[..i].contains(c), "{name}: duplicate {c}"); } }
    }
}
