//! A2: exact SMS segment counting (GSM-7 basic + extension, UCS-2).
use serde_json::{json, Value as V};

const BASIC: &str = "@£$¥èéùìòÇ\nØø\rÅåΔ_ΦΓΛΩΠΨΣΘΞÆæßÉ !\"#¤%&'()*+,-./0123456789:;<=>?¡ABCDEFGHIJKLMNOPQRSTUVWXYZÄÖÑÜ§¿abcdefghijklmnopqrstuvwxyzäöñüà";
const EXTENDED: &str = "^{}\\[~]|€\u{c}";
/// Longest text an automated reply may send as SMS before it must be shortened or go as MMS.
pub const POLICY_CHARS: usize = 1600;

pub fn count(text: &str) -> V {
    let mut units = 0usize;
    let mut gsm = true;
    for c in text.chars() {
        if BASIC.contains(c) {
            units += 1;
        } else if EXTENDED.contains(c) {
            units += 2;
        } else {
            gsm = false;
            break;
        }
    }
    let (single, multi) = if gsm { (160, 153) } else { (70, 67) };
    if !gsm {
        units = text.encode_utf16().count();
    }
    let segments = if units == 0 { 0 } else if units <= single { 1 } else { units.div_ceil(multi) };
    let room = if segments <= 1 { single } else { multi * segments };
    json!({
        "encoding": if gsm { "GSM-7" } else { "UCS-2" },
        "units": units,
        "segments": segments,
        "remaining": room.saturating_sub(units),
        "chars": text.chars().count(),
        "overLimit": text.chars().count() > POLICY_CHARS
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn segment_counts_match_the_gsm_and_ucs2_limits() {
        assert_eq!(count(&"a".repeat(160))["segments"], 1);
        assert_eq!(count(&"a".repeat(161))["segments"], 2);
        assert_eq!(count(&"a".repeat(306))["segments"], 2);
        assert_eq!(count(&"a".repeat(307))["segments"], 3);
        assert_eq!(count(&"€".repeat(80))["units"], 160);
        assert_eq!(count(&"€".repeat(81))["segments"], 2);
        assert_eq!(count(&"é".repeat(70))["encoding"], "GSM-7");
        let u = count(&"ê".repeat(70));
        assert_eq!((u["encoding"].clone(), u["segments"].clone()), (json!("UCS-2"), json!(1)));
        assert_eq!(count(&"ê".repeat(71))["segments"], 2);
        assert_eq!(count("😀")["units"], 2);
        assert_eq!(count("")["segments"], 0);
        assert_eq!(count(&"a".repeat(1601))["overLimit"], true);
    }
}
