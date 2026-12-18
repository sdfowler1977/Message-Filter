//! Smart entity detection inside message text: street addresses (single & multi-line,
//! PO Boxes, Broadway/named thoroughfares), dates & time ranges ("3-5pm", "this Friday",
//! "in 2 hours"), URLs, email addresses, phone numbers, and one-tap OTP codes.
use regex::Regex;
use serde_json::{json, Value as V};
use std::sync::OnceLock;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entity {
    pub kind: &'static str, // "address" | "date" | "url" | "email" | "phone" | "otp"
    pub text: String,
    pub start: usize, // UTF-16 code unit offset for exact Android Spannable indexing
    pub end: usize,
    pub value: String,
    pub start_ms: Option<i64>,
    pub end_ms: Option<i64>,
}

impl Entity {
    pub fn to_json(&self) -> V {
        let mut o = json!({
            "kind": self.kind,
            "text": self.text,
            "start": self.start,
            "end": self.end,
            "value": self.value,
        });
        if let Some(ms) = self.start_ms { o["startMs"] = json!(ms); }
        if let Some(ms) = self.end_ms { o["endMs"] = json!(ms); }
        o
    }
}

fn utf16_offset(s: &str, byte_idx: usize) -> usize {
    s[..byte_idx].encode_utf16().count()
}

fn re_url() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?i)\b(?:https?://[^\s<>()]+|www\.[^\s<>()]+\.[a-z]{2,}[^\s<>()]*)").unwrap())
}

fn re_email() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?i)\b[a-z0-9._%+\-]+@[a-z0-9.\-]+\.[a-z]{2,}\b").unwrap())
}

fn re_pobox() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(?i)\bP\.?\s*O\.?\s+Box\s+\d+[A-Za-z0-9\-]*(?:(?:,|\r?\n)\s*[A-Za-z][A-Za-z .\-]{1,28},\s*[A-Z]{2}(?:\s+\d{5}(?:-\d{4})?)?)?").unwrap()
    })
}

fn re_address() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(concat!(
            r"(?:^|[\s,(;\n])(",
            r"(?i:\d{1,6}[ \t]+(?:(?:N|S|E|W|NE|NW|SE|SW|North|South|East|West)\.?[ \t]+)?",
            r"(?:",
            r"(?:Broadway|Boardwalk|Esplanade|Concourse|Embarcadero|Strand|Causeway)\b",
            r"|(?:St\.|[A-Za-z0-9][A-Za-z0-9'\-]*)(?:[ \t]+(?:St\.|[A-Za-z0-9][A-Za-z0-9'\-]*)){0,3}[ \t]+",
            r"(?:Street|St|Avenue|Ave|Boulevard|Blvd|Road|Rd|Drive|Dr|Lane|Ln|",
            r"Court|Ct|Circle|Cir|Way|Place|Pl|Terrace|Ter|Parkway|Pkwy|",
            r"Highway|Hwy|Trail|Trl|Square|Sq|Loop|Pass|Plaza|Plz)\b\.?",
            r")",
            r"(?:[ \t]+(?:NE|NW|SE|SW|N|S|E|W)\.?\b)?",
            r"(?:(?:,?[ \t]+|\r?\n[ \t]*)(?:Apt\.?|Suite|Ste\.?|Unit|Fl\.?|#)[ \t]*[A-Za-z0-9\-]+)?)",
            r"(?:(?:,[ \t]*|\r?\n[ \t]*)[A-Za-z][A-Za-z .'\-]{1,28}(?:,[ \t]*|[ \t]+)",
            r"(?:AL|AK|AZ|AR|CA|CO|CT|DE|DC|FL|GA|HI|ID|IL|IN|IA|KS|KY|LA|ME|MD|MA|MI|MN|MS|MO|MT|NE|NV|NH|NJ|NM|NY|NC|ND|OH|OK|OR|PA|RI|SC|SD|TN|TX|UT|VT|VA|WA|WV|WI|WY|PR|VI|GU)\b",
            r"(?:[ \t]+\d{5}(?:-\d{4})?\b)?)?",
            r")"
        )).unwrap()
    })
}

fn re_date_iso() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?i)\b(20\d{2})-(\d{1,2})-(\d{1,2})(?:[T\s]+(\d{1,2}):(\d{2})(?:\s*(am|pm))?)?\b").unwrap())
}

fn re_date_slash() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?i)\b(\d{1,2})/(\d{1,2})(?:/(20\d{2}|\d{2}))?(?:\s+(?:at\s+)?(\d{1,2})(?::(\d{2}))?\s*(am|pm)?)?\b").unwrap())
}

fn re_date_month() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(concat!(
            r"(?i)\b(Jan(?:uary)?|Feb(?:ruary)?|Mar(?:ch)?|Apr(?:il)?|May|Jun(?:e)?|",
            r"Jul(?:y)?|Aug(?:ust)?|Sep(?:t(?:ember)?)?|Oct(?:ober)?|Nov(?:ember)?|Dec(?:ember)?)",
            r"\.?\s+(\d{1,2})(?:st|nd|rd|th)?(?:,?\s+(20\d{2}))?",
            r"(?:\s+(?:at\s+)?(\d{1,2})(?::(\d{2}))?\s*(am|pm)?)?\b"
        )).unwrap()
    })
}

fn re_date_in_rel() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?i)\bin\s+(\d{1,3})\s+(minutes?|mins?|hours?|hrs?|days?)\b").unwrap())
}

fn re_date_relative() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(concat!(
            r"(?i)\b(today|tomorrow|tonight|",
            r"(?:(?:this|next)\s+)?(?:Monday|Tuesday|Wednesday|Thursday|Friday|Saturday|Sunday|Mon|Tue|Tues|Wed|Thu|Thur|Thurs|Fri|Sat|Sun))",
            r"(?:\s+(?:at\s+)?(?:(\d{1,2})(?::(\d{2}))?\s*(am|pm)?\s*(?:-|to)\s*(\d{1,2})(?::(\d{2}))?\s*(am|pm)|(\d{1,2})(?::(\d{2}))?\s*(am|pm)|noon|midnight))?\b"
        )).unwrap()
    })
}

fn re_time_range() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(?i)\b(?:from\s+)?(\d{1,2})(?::(\d{2}))?\s*(am|pm)?\s*(?:-|to)\s*(\d{1,2})(?::(\d{2}))?\s*(am|pm)\b").unwrap()
    })
}

fn re_time_only() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?i)\b(?:at\s+)?(\d{1,2})(?::(\d{2}))?\s*(am|pm)\b").unwrap())
}

fn re_phone() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?:\+?1[\s.\-]?)?(?:\(\d{3}\)|\d{3})[\s.\-]\d{3}[\s.\-]\d{4}\b|\+\d{1,3}[\s.\-]?\d{6,12}\b").unwrap())
}

fn re_otp() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(?i)\b(?:code|otp|passcode|pin|verification|verify|security\s+code|login\s+code|one[- ]time)\b[^0-9A-Za-z]{0,12}(?:is\s+)?([A-Z]-)?(\d{4,8})\b").unwrap()
    })
}

fn trim_trailing_punct(s: &str) -> &str {
    s.trim_end_matches(|c: char| matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | ')' | ']' | '"' | '\''))
}

fn month_num(m: &str) -> Option<u32> {
    let l = m.to_ascii_lowercase();
    if l.starts_with("jan") { Some(1) } else if l.starts_with("feb") { Some(2) }
    else if l.starts_with("mar") { Some(3) } else if l.starts_with("apr") { Some(4) }
    else if l.starts_with("may") { Some(5) } else if l.starts_with("jun") { Some(6) }
    else if l.starts_with("jul") { Some(7) } else if l.starts_with("aug") { Some(8) }
    else if l.starts_with("sep") { Some(9) } else if l.starts_with("oct") { Some(10) }
    else if l.starts_with("nov") { Some(11) } else if l.starts_with("dec") { Some(12) }
    else { None }
}

fn weekday_num(w: &str) -> Option<i64> {
    let l = w.to_ascii_lowercase();
    let l = l.strip_prefix("next").or_else(|| l.strip_prefix("this")).map(|x| x.trim()).unwrap_or(&l);
    if l.starts_with("sun") { Some(0) } else if l.starts_with("mon") { Some(1) }
    else if l.starts_with("tue") { Some(2) } else if l.starts_with("wed") { Some(3) }
    else if l.starts_with("thu") { Some(4) } else if l.starts_with("fri") { Some(5) }
    else if l.starts_with("sat") { Some(6) } else { None }
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = y - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let (m, d) = (m as u64, d as u64);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe as i64 - 719468
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (y + if m <= 2 { 1 } else { 0 }, m as u32, d as u32)
}

fn local_day_and_dow(now_ms: i64, zone_min: i64) -> (i64, i64, i64, u32, u32) {
    let local_sec = now_ms / 1000 + zone_min * 60;
    let days = local_sec.div_euclid(86400);
    let dow = (days + 4).rem_euclid(7);
    let (y, m, d) = civil_from_days(days);
    (days, dow, y, m, d)
}

fn to_utc_ms(days: i64, hour: u32, min: u32, zone_min: i64) -> i64 {
    let local_sec = days * 86400 + (hour as i64) * 3600 + (min as i64) * 60;
    (local_sec - zone_min * 60) * 1000
}

fn parse_hour_min(h: Option<&str>, m: Option<&str>, ap: Option<&str>, default_h: u32) -> (u32, u32) {
    let Some(hs) = h else { return (default_h, 0); };
    let mut hour = hs.parse::<u32>().unwrap_or(default_h);
    let min = m.and_then(|x| x.parse::<u32>().ok()).unwrap_or(0).min(59);
    if let Some(a) = ap {
        let al = a.to_ascii_lowercase();
        if al == "pm" && hour < 12 { hour += 12; }
        else if al == "am" && hour == 12 { hour = 0; }
    }
    (hour.min(23), min)
}

fn overlaps(existing: &[(usize, usize)], start: usize, end: usize) -> bool {
    existing.iter().any(|&(s, e)| start < e && end > s)
}

pub fn detect(text: &str, now_ms: i64, zone_min: i64) -> Vec<Entity> {
    let mut out = Vec::new();
    let mut spans: Vec<(usize, usize)> = Vec::new();
    if text.trim().is_empty() { return out; }
    let now = if now_ms > 0 { now_ms } else { 1_797_500_000_000 };
    let (today_days, today_dow, cur_y, _, _) = local_day_and_dow(now, zone_min);

    let mut push_ent = |kind: &'static str, start_b: usize, end_b: usize, val: String, sm: Option<i64>, em: Option<i64>| {
        if overlaps(&spans, start_b, end_b) { return; }
        spans.push((start_b, end_b));
        out.push(Entity {
            kind,
            text: text[start_b..end_b].to_string(),
            start: utf16_offset(text, start_b),
            end: utf16_offset(text, end_b),
            value: val,
            start_ms: sm,
            end_ms: em,
        });
    };

    // 1. URLs
    for m in re_url().find_iter(text) {
        let raw = trim_trailing_punct(m.as_str());
        if raw.is_empty() { continue; }
        let val = if raw.to_ascii_lowercase().starts_with("http") { raw.to_string() } else { format!("https://{raw}") };
        push_ent("url", m.start(), m.start() + raw.len(), val, None, None);
    }

    // 2. Emails
    for m in re_email().find_iter(text) {
        push_ent("email", m.start(), m.end(), m.as_str().to_string(), None, None);
    }

    // 3. Explicit calendar dates (run before addresses so years cannot be swallowed into street numbers)
    for cap in re_date_iso().captures_iter(text) {
        let m = cap.get(0).unwrap();
        let (y, mo, d): (i64, u32, u32) = (cap[1].parse().unwrap_or(cur_y), cap[2].parse().unwrap_or(0), cap[3].parse().unwrap_or(0));
        if !(1..=12).contains(&mo) || !(1..=31).contains(&d) { continue; }
        let (hh, mm) = parse_hour_min(cap.get(4).map(|x| x.as_str()), cap.get(5).map(|x| x.as_str()), cap.get(6).map(|x| x.as_str()), 9);
        let sm = to_utc_ms(days_from_civil(y, mo, d), hh, mm, zone_min);
        push_ent("date", m.start(), m.end(), m.as_str().to_string(), Some(sm), Some(sm + 3_600_000));
    }

    for cap in re_date_month().captures_iter(text) {
        let m = cap.get(0).unwrap();
        let Some(mo) = month_num(&cap[1]) else { continue; };
        let d: u32 = cap[2].parse().unwrap_or(0);
        if !(1..=31).contains(&d) { continue; }
        let y: i64 = cap.get(3).and_then(|x| x.as_str().parse().ok()).unwrap_or(cur_y);
        let (hh, mm) = parse_hour_min(cap.get(4).map(|x| x.as_str()), cap.get(5).map(|x| x.as_str()), cap.get(6).map(|x| x.as_str()), 9);
        let sm = to_utc_ms(days_from_civil(y, mo, d), hh, mm, zone_min);
        push_ent("date", m.start(), m.end(), m.as_str().to_string(), Some(sm), Some(sm + 3_600_000));
    }

    for cap in re_date_slash().captures_iter(text) {
        let m = cap.get(0).unwrap();
        let (mo, d): (u32, u32) = (cap[1].parse().unwrap_or(0), cap[2].parse().unwrap_or(0));
        if !(1..=12).contains(&mo) || !(1..=31).contains(&d) { continue; }
        let y: i64 = match cap.get(3).map(|x| x.as_str()) {
            Some(ys) if ys.len() == 2 => 2000 + ys.parse::<i64>().unwrap_or(cur_y - 2000),
            Some(ys) => ys.parse().unwrap_or(cur_y),
            None => cur_y,
        };
        let (hh, mm) = parse_hour_min(cap.get(4).map(|x| x.as_str()), cap.get(5).map(|x| x.as_str()), cap.get(6).map(|x| x.as_str()), 9);
        let sm = to_utc_ms(days_from_civil(y, mo, d), hh, mm, zone_min);
        push_ent("date", m.start(), m.end(), m.as_str().to_string(), Some(sm), Some(sm + 3_600_000));
    }

    // 4. PO Box & Street addresses (single & multi-line)
    for m in re_pobox().find_iter(text) {
        let raw = trim_trailing_punct(m.as_str());
        let clean = raw.replace('\n', ", ").replace('\r', "");
        push_ent("address", m.start(), m.start() + raw.len(), clean, None, None);
    }
    for cap in re_address().captures_iter(text) {
        let Some(m) = cap.get(1) else { continue; };
        let raw = trim_trailing_punct(m.as_str());
        if raw.len() < 6 { continue; }
        let clean = raw.replace('\n', ", ").replace('\r', "");
        push_ent("address", m.start(), m.start() + raw.len(), clean, None, None);
    }

    for cap in re_date_in_rel().captures_iter(text) {
        let m = cap.get(0).unwrap();
        let qty: i64 = cap[1].parse().unwrap_or(1);
        let unit = cap[2].to_ascii_lowercase();
        let delta = if unit.starts_with("min") { qty * 60_000 }
            else if unit.starts_with("h") { qty * 3_600_000 }
            else { qty * 86_400_000 };
        let sm = now + delta;
        push_ent("date", m.start(), m.end(), m.as_str().to_string(), Some(sm), Some(sm + 3_600_000));
    }

    for cap in re_date_relative().captures_iter(text) {
        let m = cap.get(0).unwrap();
        let head = cap[1].to_ascii_lowercase();
        let day = if head == "today" || head == "tonight" {
            today_days
        } else if head == "tomorrow" {
            today_days + 1
        } else if let Some(target_dow) = weekday_num(&head) {
            let mut delta = (target_dow - today_dow).rem_euclid(7);
            if head.starts_with("next") { delta += 7; }
            else if delta == 0 && !head.starts_with("this") { delta = 7; }
            today_days + delta
        } else { continue; };

        let full_lower = m.as_str().to_ascii_lowercase();
        let (sm, em) = if cap.get(5).is_some() {
            // Range on relative day: e.g. "this Friday 3-5pm"
            let ap2 = cap.get(7).map(|x| x.as_str());
            let ap1 = cap.get(4).map(|x| x.as_str()).or(ap2);
            let (h1, m1) = parse_hour_min(cap.get(2).map(|x| x.as_str()), cap.get(3).map(|x| x.as_str()), ap1, 9);
            let (h2, m2) = parse_hour_min(cap.get(5).map(|x| x.as_str()), cap.get(6).map(|x| x.as_str()), ap2, h1 + 1);
            let s = to_utc_ms(day, h1, m1, zone_min);
            let e = to_utc_ms(day, h2, m2, zone_min).max(s + 1_800_000);
            (s, e)
        } else if full_lower.contains("noon") {
            let s = to_utc_ms(day, 12, 0, zone_min); (s, s + 3_600_000)
        } else if full_lower.contains("midnight") {
            let s = to_utc_ms(day, 0, 0, zone_min); (s, s + 3_600_000)
        } else if head == "tonight" && cap.get(8).is_none() {
            let s = to_utc_ms(day, 19, 0, zone_min); (s, s + 3_600_000)
        } else {
            let (hh, mm) = parse_hour_min(cap.get(8).map(|x| x.as_str()), cap.get(9).map(|x| x.as_str()), cap.get(10).map(|x| x.as_str()), 9);
            let s = to_utc_ms(day, hh, mm, zone_min); (s, s + 3_600_000)
        };
        push_ent("date", m.start(), m.end(), m.as_str().to_string(), Some(sm), Some(em));
    }

    for cap in re_time_range().captures_iter(text) {
        let m = cap.get(0).unwrap();
        let ap2 = cap.get(6).map(|x| x.as_str());
        let ap1 = cap.get(3).map(|x| x.as_str()).or(ap2);
        let (h1, m1) = parse_hour_min(cap.get(1).map(|x| x.as_str()), cap.get(2).map(|x| x.as_str()), ap1, 9);
        let (h2, m2) = parse_hour_min(cap.get(4).map(|x| x.as_str()), cap.get(5).map(|x| x.as_str()), ap2, h1 + 1);
        let mut day = today_days;
        if to_utc_ms(day, h1, m1, zone_min) < now { day += 1; }
        let sm = to_utc_ms(day, h1, m1, zone_min);
        let em = to_utc_ms(day, h2, m2, zone_min).max(sm + 1_800_000);
        push_ent("date", m.start(), m.end(), m.as_str().to_string(), Some(sm), Some(em));
    }

    for cap in re_time_only().captures_iter(text) {
        let m = cap.get(0).unwrap();
        let (hh, mm) = parse_hour_min(cap.get(1).map(|x| x.as_str()), cap.get(2).map(|x| x.as_str()), cap.get(3).map(|x| x.as_str()), 9);
        let mut sm = to_utc_ms(today_days, hh, mm, zone_min);
        if sm < now { sm = to_utc_ms(today_days + 1, hh, mm, zone_min); }
        push_ent("date", m.start(), m.end(), m.as_str().to_string(), Some(sm), Some(sm + 3_600_000));
    }

    // 5. Phone numbers
    for m in re_phone().find_iter(text) {
        let digits: String = m.as_str().chars().filter(|c| c.is_ascii_digit() || *c == '+').collect();
        if digits.len() < 7 { continue; }
        push_ent("phone", m.start(), m.end(), digits, None, None);
    }

    // 6. OTP / one-time verification codes (for one-tap copy chip)
    for cap in re_otp().captures_iter(text) {
        let num_m = cap.get(2).unwrap();
        let prefix = cap.get(1).map(|x| x.as_str()).unwrap_or("");
        let start_b = cap.get(1).map(|x| x.start()).unwrap_or(num_m.start());
        let code = format!("{prefix}{}", num_m.as_str());
        push_ent("otp", start_b, num_m.end(), code, None, None);
    }

    out.sort_by_key(|e| e.start);
    out
}

pub fn detect_json(text: &str, now_ms: i64, zone_min: i64) -> V {
    V::Array(detect(text, now_ms, zone_min).into_iter().map(|e| e.to_json()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_address_date_url_email_phone() {
        let now = to_utc_ms(days_from_civil(2026, 12, 17), 16, 0, -300);
        let msg = "Meet at 1600 Pennsylvania Ave NW, Washington, DC 20500 tomorrow at 3:30 PM. Details: https://example.com/plan or bob@example.com or 702-555-0199.";
        let ents = detect(msg, now, -300);
        let kinds: Vec<&str> = ents.iter().map(|e| e.kind).collect();
        assert_eq!(kinds, vec!["address", "date", "url", "email", "phone"]);
        assert_eq!(ents[1].start_ms, Some(to_utc_ms(days_from_civil(2026, 12, 18), 15, 30, -300)));
    }

    #[test]
    fn detects_time_ranges_this_friday_in_2_hours_broadway_pobox_multiline_and_otp() {
        let now = to_utc_ms(days_from_civil(2026, 12, 17), 10, 0, -300); // Thu Dec 17 2026 10:00 EST
        let e1 = detect("Meeting 3-5pm at 123 Broadway", now, -300);
        assert_eq!(e1.len(), 2, "{e1:?}");
        assert_eq!(e1[0].kind, "date");
        assert_eq!(e1[0].start_ms, Some(to_utc_ms(days_from_civil(2026, 12, 17), 15, 0, -300)));
        assert_eq!(e1[0].end_ms, Some(to_utc_ms(days_from_civil(2026, 12, 17), 17, 0, -300)));
        assert_eq!(e1[1].kind, "address");
        assert_eq!(e1[1].text, "123 Broadway");

        let e2 = detect("See you this Friday at 2pm or in 2 hours. Mail PO Box 123.", now, -300);
        assert_eq!(e2.len(), 3, "{e2:?}");
        assert_eq!(e2[0].start_ms, Some(to_utc_ms(days_from_civil(2026, 12, 18), 14, 0, -300)));
        assert_eq!(e2[1].start_ms, Some(now + 7_200_000));
        assert_eq!(e2[2].kind, "address");
        assert_eq!(e2[2].value, "PO Box 123");

        let e3 = detect("Ship to:\n742 Evergreen Terrace\nSpringfield, IL 62704", now, -300);
        assert_eq!(e3[0].kind, "address");
        assert!(e3[0].value.contains("Springfield, IL 62704"), "{e3:?}");

        let e4 = detect("Your verification code is 482910.", now, -300);
        assert_eq!(e4.len(), 1);
        assert_eq!(e4[0].kind, "otp");
        assert_eq!(e4[0].value, "482910");
    }

    #[test]
    fn orlando_health_exact_date_and_address_spans_without_clause_overmatch() {
        let now = to_utc_ms(days_from_civil(2026, 12, 17), 10, 0, -300);
        let msg1 = "The visit on Dec 4, 2026 could not be rescheduled. Please call our office.";
        let e1 = detect(msg1, now, -300);
        assert_eq!(e1.len(), 1, "must detect only Dec 4, 2026 and no bogus address: {e1:?}");
        assert_eq!(e1[0].kind, "date");
        assert_eq!(e1[0].text, "Dec 4, 2026");

        let msg2 = "Your appointment is at 12:00 PM at 3531 Little Rd, TRINITY FL 34655-1811.";
        let e2 = detect(msg2, now, -300);
        let addrs: Vec<&Entity> = e2.iter().filter(|e| e.kind == "address").collect();
        assert_eq!(addrs.len(), 1, "expected exactly one clean address: {e2:?}");
        assert_eq!(addrs[0].text, "3531 Little Rd, TRINITY FL 34655-1811");
        assert_eq!(addrs[0].value, "3531 Little Rd, TRINITY FL 34655-1811");
        let dates: Vec<&Entity> = e2.iter().filter(|e| e.kind == "date").collect();
        assert_eq!(dates.len(), 1, "expected 12:00 PM date/time: {e2:?}");
        assert!(dates[0].text.contains("12:00 PM"), "{dates:?}");

        let msg3 = "12:00 PM at 3531 Little Rd, TRINITY FL 34655-1811";
        let e3 = detect(msg3, now, -300);
        let addrs3: Vec<&Entity> = e3.iter().filter(|e| e.kind == "address").collect();
        assert_eq!(addrs3.len(), 1, "{e3:?}");
        assert_eq!(addrs3[0].text, "3531 Little Rd, TRINITY FL 34655-1811");
    }
}
