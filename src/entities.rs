//! Smart entity detection inside message text: street addresses, dates/times,
//! URLs, email addresses and phone numbers. Pure Rust, zero external SDKs.
use regex::Regex;
use serde_json::{json, Value as V};
use std::sync::OnceLock;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entity {
    pub kind: &'static str, // "address" | "date" | "url" | "email" | "phone"
    pub text: String,
    pub start: usize,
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
        if let Some(ms) = self.start_ms {
            o["startMs"] = json!(ms);
        }
        if let Some(ms) = self.end_ms {
            o["endMs"] = json!(ms);
        }
        o
    }
}

fn re_url() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(?i)\b(?:https?://[^\s<>()]+|www\.[^\s<>()]+\.[a-z]{2,}[^\s<>()]*)").unwrap()
    })
}

fn re_email() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(?i)\b[a-z0-9._%+\-]+@[a-z0-9.\-]+\.[a-z]{2,}\b").unwrap()
    })
}

fn re_address() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(concat!(
            r"(?i)\b\d{1,6}\s+(?:(?:N|S|E|W|NE|NW|SE|SW|North|South|East|West)\.?\s+)?",
            r"[A-Za-z0-9][A-Za-z0-9'.\-]*(?:\s+[A-Za-z0-9][A-Za-z0-9'.\-]*){0,3}\s+",
            r"(?:Street|St\.?|Avenue|Ave\.?|Boulevard|Blvd\.?|Road|Rd\.?|Drive|Dr\.?|Lane|Ln\.?|",
            r"Court|Ct\.?|Circle|Cir\.?|Way|Place|Pl\.?|Terrace|Ter\.?|Parkway|Pkwy\.?|",
            r"Highway|Hwy\.?|Trail|Trl\.?|Square|Sq\.?|Loop|Pass|Plaza|Plz\.?)",
            r"(?:\s+(?:NE|NW|SE|SW|N|S|E|W)\.?)?",
            r"(?:,?\s+(?:Apt\.?|Suite|Ste\.?|Unit|Fl\.?|#)\s*[A-Za-z0-9\-]+)?",
            r"(?:,\s*[A-Za-z][A-Za-z .\-]{1,28}(?:,\s*[A-Z]{2}(?:\s+\d{5}(?:-\d{4})?)?)?)?"
        )).unwrap()
    })
}

fn re_date_iso() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(?i)\b(20\d{2})-(\d{1,2})-(\d{1,2})(?:[T\s]+(\d{1,2}):(\d{2})(?:\s*(am|pm))?)?\b").unwrap()
    })
}

fn re_date_slash() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(?i)\b(\d{1,2})/(\d{1,2})(?:/(20\d{2}|\d{2}))?(?:\s+(?:at\s+)?(\d{1,2})(?::(\d{2}))?\s*(am|pm)?)?\b").unwrap()
    })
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

fn re_date_relative() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(concat!(
            r"(?i)\b(today|tomorrow|tonight|",
            r"(?:next\s+)?(?:Monday|Tuesday|Wednesday|Thursday|Friday|Saturday|Sunday|Mon|Tue|Tues|Wed|Thu|Thur|Thurs|Fri|Sat|Sun))",
            r"(?:\s+(?:at\s+)?(?:(\d{1,2})(?::(\d{2}))?\s*(am|pm)|noon|midnight))?\b"
        )).unwrap()
    })
}

fn re_time_only() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(?i)\b(?:at\s+)?(\d{1,2})(?::(\d{2}))?\s*(am|pm)\b").unwrap()
    })
}

fn re_phone() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(?:\+?1[\s.\-]?)?(?:\(\d{3}\)|\d{3})[\s.\-]\d{3}[\s.\-]\d{4}\b|\+\d{1,3}[\s.\-]?\d{6,12}\b").unwrap()
    })
}

fn trim_trailing_punct(s: &str) -> &str {
    s.trim_end_matches(|c: char| matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | ')' | ']' | '"' | '\''))
}

fn month_num(m: &str) -> Option<u32> {
    let l = m.to_ascii_lowercase();
    if l.starts_with("jan") { Some(1) }
    else if l.starts_with("feb") { Some(2) }
    else if l.starts_with("mar") { Some(3) }
    else if l.starts_with("apr") { Some(4) }
    else if l.starts_with("may") { Some(5) }
    else if l.starts_with("jun") { Some(6) }
    else if l.starts_with("jul") { Some(7) }
    else if l.starts_with("aug") { Some(8) }
    else if l.starts_with("sep") { Some(9) }
    else if l.starts_with("oct") { Some(10) }
    else if l.starts_with("nov") { Some(11) }
    else if l.starts_with("dec") { Some(12) }
    else { None }
}

fn weekday_num(w: &str) -> Option<i64> {
    let l = w.to_ascii_lowercase();
    let l = l.strip_prefix("next").map(|x| x.trim()).unwrap_or(&l);
    if l.starts_with("sun") { Some(0) }
    else if l.starts_with("mon") { Some(1) }
    else if l.starts_with("tue") { Some(2) }
    else if l.starts_with("wed") { Some(3) }
    else if l.starts_with("thu") { Some(4) }
    else if l.starts_with("fri") { Some(5) }
    else if l.starts_with("sat") { Some(6) }
    else { None }
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = y - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = m as u64;
    let d = d as u64;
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

fn overlaps(existing: &[Entity], start: usize, end: usize) -> bool {
    existing.iter().any(|e| start < e.end && end > e.start)
}

/// Detect smart entities in message text. now_ms is epoch ms; zone_min is UTC offset in minutes.
pub fn detect(text: &str, now_ms: i64, zone_min: i64) -> Vec<Entity> {
    let mut out = Vec::new();
    if text.trim().is_empty() {
        return out;
    }
    let now = if now_ms > 0 { now_ms } else { 1_797_500_000_000 };
    let (today_days, today_dow, cur_y, _cur_m, _cur_d) = local_day_and_dow(now, zone_min);

    for m in re_url().find_iter(text) {
        let raw = trim_trailing_punct(m.as_str());
        if raw.is_empty() { continue; }
        let start = m.start();
        let end = start + raw.len();
        let val = if raw.to_ascii_lowercase().starts_with("http") {
            raw.to_string()
        } else {
            format!("https://{raw}")
        };
        out.push(Entity { kind: "url", text: raw.to_string(), start, end, value: val, start_ms: None, end_ms: None });
    }

    for m in re_email().find_iter(text) {
        if overlaps(&out, m.start(), m.end()) { continue; }
        out.push(Entity {
            kind: "email",
            text: m.as_str().to_string(),
            start: m.start(),
            end: m.end(),
            value: m.as_str().to_string(),
            start_ms: None,
            end_ms: None,
        });
    }

    for m in re_address().find_iter(text) {
        let raw = trim_trailing_punct(m.as_str());
        if raw.len() < 6 { continue; }
        let start = m.start();
        let end = start + raw.len();
        if overlaps(&out, start, end) { continue; }
        out.push(Entity {
            kind: "address",
            text: raw.to_string(),
            start,
            end,
            value: raw.to_string(),
            start_ms: None,
            end_ms: None,
        });
    }

    for cap in re_date_iso().captures_iter(text) {
        let m = cap.get(0).unwrap();
        if overlaps(&out, m.start(), m.end()) { continue; }
        let y: i64 = cap[1].parse().unwrap_or(cur_y);
        let mo: u32 = cap[2].parse().unwrap_or(1);
        let d: u32 = cap[3].parse().unwrap_or(1);
        if !(1..=12).contains(&mo) || !(1..=31).contains(&d) { continue; }
        let (hh, mm) = parse_hour_min(cap.get(4).map(|x| x.as_str()), cap.get(5).map(|x| x.as_str()), cap.get(6).map(|x| x.as_str()), 9);
        let s_ms = to_utc_ms(days_from_civil(y, mo, d), hh, mm, zone_min);
        out.push(Entity {
            kind: "date",
            text: m.as_str().to_string(),
            start: m.start(),
            end: m.end(),
            value: m.as_str().to_string(),
            start_ms: Some(s_ms),
            end_ms: Some(s_ms + 3_600_000),
        });
    }

    for cap in re_date_month().captures_iter(text) {
        let m = cap.get(0).unwrap();
        if overlaps(&out, m.start(), m.end()) { continue; }
        let Some(mo) = month_num(&cap[1]) else { continue; };
        let d: u32 = cap[2].parse().unwrap_or(0);
        if !(1..=31).contains(&d) { continue; }
        let y: i64 = cap.get(3).and_then(|x| x.as_str().parse().ok()).unwrap_or(cur_y);
        let (hh, mm) = parse_hour_min(cap.get(4).map(|x| x.as_str()), cap.get(5).map(|x| x.as_str()), cap.get(6).map(|x| x.as_str()), 9);
        let s_ms = to_utc_ms(days_from_civil(y, mo, d), hh, mm, zone_min);
        out.push(Entity {
            kind: "date",
            text: m.as_str().to_string(),
            start: m.start(),
            end: m.end(),
            value: m.as_str().to_string(),
            start_ms: Some(s_ms),
            end_ms: Some(s_ms + 3_600_000),
        });
    }

    for cap in re_date_slash().captures_iter(text) {
        let m = cap.get(0).unwrap();
        if overlaps(&out, m.start(), m.end()) { continue; }
        let mo: u32 = cap[1].parse().unwrap_or(0);
        let d: u32 = cap[2].parse().unwrap_or(0);
        if !(1..=12).contains(&mo) || !(1..=31).contains(&d) { continue; }
        let y: i64 = match cap.get(3).map(|x| x.as_str()) {
            Some(ys) if ys.len() == 2 => 2000 + ys.parse::<i64>().unwrap_or(cur_y - 2000),
            Some(ys) => ys.parse().unwrap_or(cur_y),
            None => cur_y,
        };
        let (hh, mm) = parse_hour_min(cap.get(4).map(|x| x.as_str()), cap.get(5).map(|x| x.as_str()), cap.get(6).map(|x| x.as_str()), 9);
        let s_ms = to_utc_ms(days_from_civil(y, mo, d), hh, mm, zone_min);
        out.push(Entity {
            kind: "date",
            text: m.as_str().to_string(),
            start: m.start(),
            end: m.end(),
            value: m.as_str().to_string(),
            start_ms: Some(s_ms),
            end_ms: Some(s_ms + 3_600_000),
        });
    }

    for cap in re_date_relative().captures_iter(text) {
        let m = cap.get(0).unwrap();
        if overlaps(&out, m.start(), m.end()) { continue; }
        let head = cap[1].to_ascii_lowercase();
        let day = if head == "today" || head == "tonight" {
            today_days
        } else if head == "tomorrow" {
            today_days + 1
        } else if let Some(target_dow) = weekday_num(&head) {
            let mut delta = (target_dow - today_dow).rem_euclid(7);
            if delta == 0 || head.starts_with("next") {
                delta += 7;
            }
            today_days + delta
        } else {
            continue;
        };
        let full_lower = m.as_str().to_ascii_lowercase();
        let (hh, mm) = if full_lower.contains("noon") {
            (12, 0)
        } else if full_lower.contains("midnight") {
            (0, 0)
        } else if head == "tonight" && cap.get(2).is_none() {
            (19, 0)
        } else {
            parse_hour_min(cap.get(2).map(|x| x.as_str()), cap.get(3).map(|x| x.as_str()), cap.get(4).map(|x| x.as_str()), 9)
        };
        let s_ms = to_utc_ms(day, hh, mm, zone_min);
        out.push(Entity {
            kind: "date",
            text: m.as_str().to_string(),
            start: m.start(),
            end: m.end(),
            value: m.as_str().to_string(),
            start_ms: Some(s_ms),
            end_ms: Some(s_ms + 3_600_000),
        });
    }

    for cap in re_time_only().captures_iter(text) {
        let m = cap.get(0).unwrap();
        if overlaps(&out, m.start(), m.end()) { continue; }
        let (hh, mm) = parse_hour_min(cap.get(1).map(|x| x.as_str()), cap.get(2).map(|x| x.as_str()), cap.get(3).map(|x| x.as_str()), 9);
        let mut s_ms = to_utc_ms(today_days, hh, mm, zone_min);
        if s_ms < now {
            s_ms = to_utc_ms(today_days + 1, hh, mm, zone_min);
        }
        out.push(Entity {
            kind: "date",
            text: m.as_str().to_string(),
            start: m.start(),
            end: m.end(),
            value: m.as_str().to_string(),
            start_ms: Some(s_ms),
            end_ms: Some(s_ms + 3_600_000),
        });
    }

    for m in re_phone().find_iter(text) {
        if overlaps(&out, m.start(), m.end()) { continue; }
        let digits: String = m.as_str().chars().filter(|c| c.is_ascii_digit() || *c == '+').collect();
        if digits.len() < 7 { continue; }
        out.push(Entity {
            kind: "phone",
            text: m.as_str().to_string(),
            start: m.start(),
            end: m.end(),
            value: digits,
            start_ms: None,
            end_ms: None,
        });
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
        assert!(ents[0].text.contains("1600 Pennsylvania Ave NW"));
        assert_eq!(ents[1].text, "tomorrow at 3:30 PM");
        assert_eq!(ents[1].start_ms, Some(to_utc_ms(days_from_civil(2026, 12, 18), 15, 30, -300)));
        assert_eq!(ents[2].value, "https://example.com/plan");
        assert_eq!(ents[3].value, "bob@example.com");
        assert_eq!(ents[4].value, "7025550199");
    }

    #[test]
    fn detects_month_day_and_iso_dates() {
        let now = to_utc_ms(days_from_civil(2026, 12, 17), 10, 0, -300);
        let ents = detect("Appointment on Dec 22, 2026 at 10:15 AM or 2026-12-23 14:00", now, -300);
        assert_eq!(ents.len(), 2);
        assert_eq!(ents[0].kind, "date");
        assert_eq!(ents[0].start_ms, Some(to_utc_ms(days_from_civil(2026, 12, 22), 10, 15, -300)));
        assert_eq!(ents[1].kind, "date");
        assert_eq!(ents[1].start_ms, Some(to_utc_ms(days_from_civil(2026, 12, 23), 14, 0, -300)));
    }
}
