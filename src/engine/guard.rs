//! B1/B2/C4 guards, opt-out words (B4) and the optional user guardrails (B8).
use super::event::Event;
use super::flow::Facts;
use super::matcher::{self, fold};
use super::template::{clock, Rng};
use serde_json::Value as V;

fn s(v: &V) -> &str {
    v.as_str().unwrap_or("")
}
pub fn human(secs: i64) -> String {
    match secs {
        s if s < 90 => format!("{s} s"),
        s if s < 5400 => format!("{} min", s / 60),
        s if s < 172800 => format!("{} h", s / 3600),
        s => format!("{} days", s / 86400),
    }
}
fn wildcard(pattern: &str, value: &str) -> bool {
    let p = fold(pattern);
    if p == "*" {
        return true;
    }
    let re = format!("^{}$", regex::escape(&p).replace("\\*", ".*"));
    matcher::compile(&re).map(|r| r.is_match(&fold(value))).unwrap_or(false)
}
/// "HH:MM" to minutes after midnight.
pub fn minutes(x: &str) -> Option<i64> {
    let (h, m) = x.trim().split_once(':')?;
    let (h, m): (i64, i64) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}
/// Days 1..7 (Monday first), start and end "HH:MM"; overnight windows wrap past midnight.
pub fn in_window(w: &V, now: i64, zone: i64) -> bool {
    let c = clock(now, zone);
    let at = c.hour * 60 + c.minute;
    let days: Vec<i64> = w["days"].as_array().map(|d| d.iter().filter_map(V::as_i64).collect()).unwrap_or_else(|| (1..=7).collect());
    let (Some(a), Some(b)) = (minutes(s(&w["start"])), minutes(s(&w["end"]))) else { return days.contains(&c.weekday) };
    if a <= b {
        days.contains(&c.weekday) && at >= a && at < b
    } else {
        // Overnight: the part after midnight belongs to the previous day's window.
        let yesterday = if c.weekday == 1 { 7 } else { c.weekday - 1 };
        (days.contains(&c.weekday) && at >= a) || (days.contains(&yesterday) && at < b)
    }
}

pub fn check(t: &str, n: &V, ev: &Event, f: &Facts, rng: &mut Rng) -> Result<String, String> {
    match t {
        "Audience" => {
            let who = [ev.sender.as_str(), ev.name.as_str()];
            let include: Vec<&str> = n["include"].as_array().map(|a| a.iter().filter_map(V::as_str).collect()).unwrap_or_default();
            let exclude: Vec<&str> = n["exclude"].as_array().map(|a| a.iter().filter_map(V::as_str).collect()).unwrap_or_default();
            if exclude.iter().any(|p| who.iter().any(|w| !w.is_empty() && wildcard(p, w))) {
                return Err("sender is on the exclude list".into());
            }
            if !include.is_empty() && !include.iter().any(|p| who.iter().any(|w| !w.is_empty() && wildcard(p, w))) {
                return Err("sender is not on the include list".into());
            }
            match s(&n["who"]) {
                "contacts" if !ev.contact => return Err("only contacts".into()),
                "strangers" if ev.contact => return Err("only people not in contacts".into()),
                _ => {}
            }
            let group = ev.members.len() > 1;
            match s(&n["groups"]) {
                "only" if !group => return Err("only group conversations".into()),
                "none" if group => return Err("not in group conversations".into()),
                _ => {}
            }
            if let Some(ch) = n["channels"].as_array().filter(|a| !a.is_empty()) {
                if !ch.iter().any(|c| c == ev.channel.kind() || c.as_str() == Some(&ev.channel.source())) {
                    return Err(format!("not for {}", ev.channel.kind()));
                }
            }
            if let Some(sim) = n["sim"].as_i64().filter(|x| *x >= 0) {
                if ev.subscription != sim {
                    return Err(format!("only SIM {sim}"));
                }
            }
            Ok("audience matches".into())
        }
        "Window" => {
            if in_window(n, f.now, f.zone) { Ok("inside the time window".into()) } else { Err("outside the time window".into()) }
        }
        "Cooldown" => {
            let secs = n["seconds"].as_i64().unwrap_or(3600);
            match f.last_fire {
                Some(at) if secs <= 0 || f.now - at < secs * 1000 => Err(format!("cooldown: replied {} ago", human((f.now - at) / 1000))),
                _ => Ok("no recent reply".into()),
            }
        }
        "Repeat" => {
            let secs = n["seconds"].as_i64().unwrap_or(600);
            match &f.last_text {
                Some((t, at)) if fold(t) == fold(&ev.text) && f.now - at < secs * 1000 => Err("same message answered moments ago".into()),
                _ => Ok("not a repeat".into()),
            }
        }
        "Probability" => {
            let p = n["p"].as_f64().unwrap_or(1.0);
            if rng.unit() < p { Ok(format!("chance {:.0}% hit", p * 100.0)) } else { Err(format!("chance {:.0}% missed", p * 100.0)) }
        }
        "Budget" => {
            let per = n["perContactHour"].as_i64().unwrap_or(0);
            let all = n["globalHour"].as_i64().unwrap_or(0);
            if per > 0 && f.contact_hour >= per {
                return Err(format!("hourly limit of {per} replies to this contact reached"));
            }
            if all > 0 && f.global_hour >= all {
                return Err(format!("hourly limit of {all} automated replies reached"));
            }
            Ok("within budget".into())
        }
        "Category" => {
            let allowed: Vec<i64> = n["in"].as_array().map(|a| a.iter().filter_map(V::as_i64).collect()).unwrap_or_default();
            if allowed.is_empty() || allowed.contains(&ev.category) { Ok("category allowed".into()) } else { Err(format!("category {} not handled", crate::CATS.get(ev.category as usize).unwrap_or(&"General"))) }
        }
        "FirstMessage" => {
            if f.earlier_inbound == 0 { Ok("first message from this sender".into()) } else { Err("not the first message from this sender".into()) }
        }
        _ => Ok(String::new()),
    }
}

/// B4: a whole-message opt-out or opt-in keyword.
pub fn consent(text: &str) -> Option<&'static str> {
    let t = fold(text);
    let t = t.trim_matches(|c: char| !c.is_alphanumeric());
    match t {
        "stop" | "stopall" | "stop all" | "unsubscribe" | "end" | "quit" | "cancel" | "revoke" | "optout" | "opt out" => Some("out"),
        "start" | "unstop" | "yes" => Some("in"),
        _ => None,
    }
}

/// C10: owner commands like "#sd pause" from the owner's number or typed in the app.
pub fn command(text: &str, prefix: &str) -> Option<(String, String)> {
    let t = text.trim();
    let p = if prefix.trim().is_empty() { "#sd" } else { prefix.trim() };
    let rest = t.strip_prefix(p).or_else(|| t.to_lowercase().starts_with(&p.to_lowercase()).then(|| &t[p.len()..]))?;
    let mut parts = rest.trim().splitn(2, ' ');
    let verb = parts.next()?.to_lowercase();
    let arg = parts.next().unwrap_or("").trim().to_string();
    matches!(verb.as_str(), "pause" | "resume" | "ignore" | "unignore" | "status" | "dryrun" | "live" | "stopflow" | "startflow").then_some((verb, arg))
}

/// C11: hooks may only reach this phone's own network (no cloud endpoints by surprise).
pub fn private_url(url: &str) -> Result<(), String> {
    let rest = url.strip_prefix("http://").or_else(|| url.strip_prefix("https://")).ok_or("Use an http:// or https:// address")?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.rsplit_once('@').map(|x| x.1).unwrap_or(host);
    let host = if host.starts_with('[') { host.split(']').next().unwrap_or("").trim_start_matches('[') } else { host.split(':').next().unwrap_or("") };
    let h = host.to_lowercase();
    let octets: Vec<u8> = h.split('.').filter_map(|x| x.parse().ok()).collect();
    let private = h == "localhost"
        || h.ends_with(".local")
        || h.ends_with(".lan")
        || h.ends_with(".ts.net")
        || h == "::1"
        || h.starts_with("fd")
        || (octets.len() == 4 && h.split('.').count() == 4 && match (octets[0], octets[1]) {
            (10, _) | (127, _) | (192, 168) => true,
            (172, b) => (16..=31).contains(&b),
            (100, b) => (64..=127).contains(&b),
            (169, 254) => true,
            _ => false,
        });
    if private { Ok(()) } else { Err(format!("{host} is not on your private network")) }
}

pub enum Verdict {
    Pass,
    Redact(String),
    Draft(String),
    Block(String),
}
/// B8: only rules the user turned on. Off (the default) always passes.
pub fn guardrails(g: &V, text: &str) -> Verdict {
    if g["enabled"] != true {
        return Verdict::Pass;
    }
    let mut hit: Option<String> = None;
    let folded = fold(text);
    for w in g["blocked"].as_str().unwrap_or("").split([',', '\n']).map(fold).filter(|w| !w.is_empty()) {
        if folded.contains(&w) {
            hit = Some(format!("contains \"{w}\""));
        }
    }
    let pii = matcher::compile(r"\b(?:\d[ -]?){13,19}\b|\b\d{3}-\d{2}-\d{4}\b").unwrap();
    if g["pii"] == true && pii.is_match(text) && hit.is_none() {
        hit = Some("looks like a card or social security number".into());
    }
    if g["links"] == true && hit.is_none() {
        let allowed: Vec<String> = g["allowLinks"].as_str().unwrap_or("").split([',', ' ', '\n']).map(fold).filter(|x| !x.is_empty()).collect();
        let url = matcher::compile(r"https?://([^/\s]+)").unwrap();
        for c in url.captures_iter(text) {
            let host = fold(&c[1]);
            if !allowed.iter().any(|a| host == *a || host.ends_with(&format!(".{a}"))) {
                hit = Some(format!("link to {host}"));
            }
        }
    }
    if let Some(max) = g["maxChars"].as_u64().filter(|m| *m > 0) {
        if text.chars().count() as u64 > max && hit.is_none() {
            hit = Some(format!("longer than {max} characters"));
        }
    }
    let Some(why) = hit else { return Verdict::Pass };
    match s(&g["action"]) {
        "redact" => Verdict::Redact(pii.replace_all(text, "[removed]").to_string()),
        "block" => Verdict::Block(why),
        _ => Verdict::Draft(why),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn windows_wrap_overnight_and_respect_days() {
        // 2026-12-13 is a Sunday; 1_797_169_200_000 is 08:40 local at UTC-5.
        let now = 1_797_169_200_000i64;
        assert!(in_window(&json!({"start":"08:00","end":"09:00"}), now, -300));
        assert!(!in_window(&json!({"start":"09:00","end":"17:00"}), now, -300));
        assert!(in_window(&json!({"start":"22:00","end":"09:00","days":[6]}), now, -300), "Saturday night runs into Sunday morning");
        assert!(!in_window(&json!({"start":"22:00","end":"09:00","days":[7]}), now, -300));
        assert!(!in_window(&json!({"days":[1,2,3,4,5]}), now, -300));
    }
    #[test]
    fn consent_words_commands_and_private_hooks() {
        assert_eq!(consent(" STOP "), Some("out"));
        assert_eq!(consent("Stop."), Some("out"));
        assert_eq!(consent("stop by later"), None);
        assert_eq!(consent("UNSTOP"), Some("in"));
        assert_eq!(command("#sd pause", ""), Some(("pause".into(), "".into())));
        assert_eq!(command("#SD ignore +17025550101", "#sd"), Some(("ignore".into(), "+17025550101".into())));
        assert_eq!(command("pause", ""), None);
        assert!(private_url("http://192.168.1.20:8080/hook").is_ok());
        assert!(private_url("http://100.101.1.2/x").is_ok() && private_url("https://nas.local/x").is_ok());
        assert!(private_url("https://example.com/x").is_err());
        assert!(private_url("http://user@8.8.8.8/x").is_err());
    }
    #[test]
    fn guardrails_do_nothing_until_the_user_turns_them_on() {
        assert!(matches!(guardrails(&json!({}), "card 4111 1111 1111 1111"), Verdict::Pass));
        let g = json!({"enabled":true,"pii":true,"action":"redact"});
        match guardrails(&g, "card 4111 1111 1111 1111 ok") { Verdict::Redact(x) => assert!(x.contains("[removed]")), _ => panic!() }
        let g = json!({"enabled":true,"blocked":"refund","action":"block"});
        assert!(matches!(guardrails(&g, "No refund"), Verdict::Block(_)));
        let g = json!({"enabled":true,"links":true,"allowLinks":"example.org"});
        assert!(matches!(guardrails(&g, "see https://evil.test/a"), Verdict::Draft(_)));
        assert!(matches!(guardrails(&g, "see https://www.example.org/a"), Verdict::Pass));
    }
}
