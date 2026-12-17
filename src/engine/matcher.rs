//! A3: one match kernel for flows, rules and the simulator.
use regex::{Regex, RegexBuilder};
use serde_json::Value as V;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    Any,
    Exact,
    Contains,
    Starts,
    Ends,
    Wildcard,
    Regex,
    Similar,
}

#[derive(Clone, Debug)]
pub struct Matcher {
    pub mode: Mode,
    alternatives: Vec<String>,
    regex: Option<Regex>,
    pub negate: bool,
    pub threshold: f64,
}

/// Lowercase, strip common Latin accents, collapse whitespace.
pub fn fold(x: &str) -> String {
    let mapped: String = x
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
            'ç' => 'c',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ñ' => 'n',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ý' | 'ÿ' => 'y',
            '\u{2019}' | '\u{2018}' => '\'',
            c => c,
        })
        .collect();
    mapped.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// "a//b" means a or b; a literal "//" is written "\/\/".
fn split(pattern: &str) -> Vec<String> {
    pattern
        .replace("\\/\\/", "\u{1}")
        .split("//")
        .map(|p| fold(&p.replace('\u{1}', "//")))
        .filter(|p| !p.is_empty())
        .collect()
}

pub fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().take(400).collect();
    let b: Vec<char> = b.chars().take(400).collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut cur = vec![i + 1; b.len() + 1];
        for (j, cb) in b.iter().enumerate() {
            cur[j + 1] = (prev[j] + usize::from(ca != cb)).min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        prev = cur;
    }
    prev[b.len()]
}

/// 1.0 means identical after folding.
pub fn similarity(a: &str, b: &str) -> f64 {
    let (a, b) = (fold(a), fold(b));
    let n = a.chars().count().max(b.chars().count());
    if n == 0 {
        return 1.0;
    }
    1.0 - levenshtein(&a, &b) as f64 / n as f64
}

fn words(hay: &str, needle: &str) -> bool {
    let mut from = 0;
    while let Some(i) = hay[from..].find(needle) {
        let at = from + i;
        let end = at + needle.len();
        let before = hay[..at].chars().next_back().map_or(true, |c| !c.is_alphanumeric());
        let after = hay[end..].chars().next().map_or(true, |c| !c.is_alphanumeric());
        if before && after {
            return true;
        }
        from = at + needle.len().max(1);
        if from >= hay.len() {
            break;
        }
    }
    false
}

impl Matcher {
    pub fn parse(v: &V) -> Result<Matcher, String> {
        let mode = match v["mode"].as_str().unwrap_or("contains") {
            "any" => Mode::Any,
            "exact" => Mode::Exact,
            "contains" => Mode::Contains,
            "starts" => Mode::Starts,
            "ends" => Mode::Ends,
            "wildcard" => Mode::Wildcard,
            "regex" => Mode::Regex,
            "similar" => Mode::Similar,
            m => return Err(format!("Unknown match mode {m}")),
        };
        let pattern = v["pattern"].as_str().unwrap_or("");
        if mode != Mode::Any && pattern.trim().is_empty() {
            return Err("Enter what the message should match".into());
        }
        if pattern.len() > 4000 {
            return Err("Match pattern is too long".into());
        }
        let threshold = v["threshold"].as_f64().unwrap_or(0.8).clamp(0.3, 1.0);
        let regex = match mode {
            Mode::Regex => Some(compile(pattern)?),
            Mode::Wildcard => {
                let alts: Vec<String> = split(pattern)
                    .iter()
                    .map(|a| regex::escape(a).replace("\\*", ".*").replace("\\?", "."))
                    .collect();
                Some(compile(&format!("^(?:{})$", alts.join("|")))?)
            }
            _ => None,
        };
        Ok(Matcher { mode, alternatives: split(pattern), regex, negate: v["negate"] == true, threshold })
    }
    /// Captures on a hit (index 0 is the whole match), None on a miss.
    pub fn test(&self, text: &str) -> Option<Vec<String>> {
        let folded = fold(text);
        let hit: Option<Vec<String>> = match self.mode {
            Mode::Any => Some(vec![text.to_string()]),
            Mode::Exact => self.alternatives.iter().any(|a| *a == folded).then(|| vec![text.to_string()]),
            Mode::Contains => self.alternatives.iter().find(|a| words(&folded, a)).map(|a| vec![a.clone()]),
            Mode::Starts => self.alternatives.iter().find(|a| folded.starts_with(a.as_str())).map(|a| vec![a.clone()]),
            Mode::Ends => self.alternatives.iter().find(|a| folded.ends_with(a.as_str())).map(|a| vec![a.clone()]),
            Mode::Wildcard => self.regex.as_ref().and_then(|r| r.is_match(&folded).then(|| vec![text.to_string()])),
            Mode::Regex => self.regex.as_ref().and_then(|r| {
                r.captures(text).map(|c| c.iter().map(|m| m.map(|m| m.as_str().to_string()).unwrap_or_default()).collect())
            }),
            Mode::Similar => {
                let n = folded.chars().count();
                self.alternatives
                    .iter()
                    .find(|a| {
                        let m = a.chars().count();
                        let window = ((1.0 - self.threshold) * n.max(m) as f64).ceil() as usize;
                        n.abs_diff(m) <= window && similarity(a, &folded) >= self.threshold
                    })
                    .map(|a| vec![a.clone()])
            }
        };
        match (hit, self.negate) {
            (Some(c), false) => Some(c),
            (None, true) => Some(vec![text.to_string()]),
            _ => None,
        }
    }
    pub fn is_catch_all(&self) -> bool {
        self.mode == Mode::Any && !self.negate
    }
}

/// Regex in an isolated, linear-time engine with a size cap; (?is) by default.
pub fn compile(pattern: &str) -> Result<Regex, String> {
    RegexBuilder::new(pattern)
        .case_insensitive(true)
        .dot_matches_new_line(true)
        .size_limit(1 << 20)
        .dfa_size_limit(1 << 20)
        .build()
        .map_err(|e| format!("Pattern error: {}", e.to_string().lines().last().unwrap_or("invalid")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn m(mode: &str, p: &str) -> Matcher {
        Matcher::parse(&json!({"mode":mode,"pattern":p})).unwrap()
    }
    #[test]
    fn every_match_mode_behaves_like_its_name() {
        assert!(m("exact", "hello//hi there").test("  Hi   THERE ").is_some());
        assert!(m("exact", "hello").test("hello you").is_none());
        assert!(m("contains", "price").test("What is the PRICE?").is_some());
        assert!(m("contains", "price").test("priceless").is_none(), "whole words only");
        assert!(m("contains", "cafe").test("Meet at the Café").is_some(), "accents fold");
        assert!(m("starts", "hi").test("Hi Bob").is_some() && m("ends", "bob").test("Hi Bob").is_some());
        assert!(m("wildcard", "where * you//are you *").test("where are you").is_some());
        assert!(m("wildcard", "a\\/\\/b").test("a//b").is_some());
        let caps = m("regex", r"order (?P<n>\d+)").test("Status of ORDER 552?").unwrap();
        assert_eq!(caps[1], "552");
        assert!(m("similar", "are you open today").test("are u open today").is_some());
        assert!(m("similar", "are you open today").test("send me the menu").is_none());
        assert!(m("any", "").test("anything").is_some() && m("any", "").is_catch_all());
        let not = Matcher::parse(&json!({"mode":"contains","pattern":"stop","negate":true})).unwrap();
        assert!(not.test("hello").is_some() && not.test("please stop").is_none());
        assert!(Matcher::parse(&json!({"mode":"regex","pattern":"(unclosed"})).is_err());
        assert!(Matcher::parse(&json!({"mode":"contains","pattern":" "})).is_err());
        assert_eq!(levenshtein("kitten", "sitting"), 3);
    }
}
