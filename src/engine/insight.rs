//! C7/C8: an offline extractive summary, a lexicon sentiment score and intent tags
//! from the user's own example phrases. Descriptive only; nothing here blocks a send.
use super::matcher::{fold, similarity};
use serde_json::{json, Value as V};

fn s(v: &V) -> &str {
    v.as_str().unwrap_or("")
}
const POS: [&str; 22] = ["thanks", "thank", "great", "awesome", "love", "perfect", "good", "nice", "happy", "yes", "sure", "excellent", "amazing", "appreciate", "glad", "wonderful", "cool", "ok", "okay", "fantastic", "best", "helpful"];
const NEG: [&str; 24] = ["bad", "terrible", "awful", "hate", "angry", "upset", "worst", "never", "wrong", "broken", "refund", "complaint", "annoyed", "disappointed", "useless", "scam", "rude", "late", "problem", "issue", "stupid", "ridiculous", "unacceptable", "cancel"];

/// -1 (negative) .. 1 (positive).
pub fn sentiment(text: &str) -> f64 {
    let words: Vec<String> = fold(text).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect();
    let mut score = 0.0;
    let mut flip = false;
    for w in &words {
        if matches!(w.as_str(), "not" | "no" | "dont" | "isnt") {
            flip = true;
            continue;
        }
        let v = if POS.contains(&w.as_str()) { 1.0 } else if NEG.contains(&w.as_str()) { -1.0 } else { 0.0 };
        if v != 0.0 {
            score += if flip { -v } else { v };
            flip = false;
        }
    }
    let upper = text.chars().filter(|c| c.is_uppercase()).count();
    if (upper > 8 && text.chars().filter(|c| c.is_lowercase()).count() < 3) || text.contains("!!!") {
        score -= 0.5;
    }
    (score / (words.len() as f64).sqrt().max(1.0)).clamp(-1.0, 1.0)
}

/// Sets look like {"pricing": ["how much", "price"], ...}. Best match at or above 0.6.
pub fn intent(text: &str, sets: &V) -> Option<(String, f64)> {
    let t = fold(text);
    let words: Vec<&str> = t.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let mut best: Option<(String, f64)> = None;
    for (name, examples) in sets.as_object()? {
        for ex in examples.as_array().into_iter().flatten() {
            let e = fold(s(ex));
            if e.is_empty() {
                continue;
            }
            let n = e.split(' ').count().max(1);
            let contained = if words.windows(n).any(|w| w.join(" ") == e) { (0.85 + 0.03 * n as f64).min(0.99) } else { 0.0 };
            let score = similarity(&t, &e).max(contained);
            if score >= 0.6 && best.as_ref().map_or(true, |b| score > b.1) {
                best = Some((name.clone(), score));
            }
        }
    }
    best
}
pub fn default_intents() -> V {
    json!({
        "greeting": ["hi", "hello", "hey", "good morning", "good evening"],
        "pricing": ["how much", "price", "cost", "rates", "quote"],
        "hours": ["are you open", "what time", "hours", "open today", "when do you close"],
        "human": ["talk to a person", "real person", "human", "call me", "speak to someone"],
        "complaint": ["not happy", "complaint", "refund", "this is wrong", "terrible service"]
    })
}

/// Up to three sentences that carry the most content words, labeled by who said them.
pub fn summary(history: &[V]) -> String {
    let mut scored: Vec<(f64, usize, String)> = vec![];
    for (i, h) in history.iter().enumerate() {
        let who = if h[0] == "Sent" { "Me" } else { "Them" };
        for sent in s(&h[1]).split(['.', '!', '?', '\n']).map(str::trim).filter(|x| x.len() > 3) {
            let words = sent.split_whitespace().filter(|w| w.len() > 3).count() as f64;
            let digits = if sent.chars().any(|c| c.is_ascii_digit()) { 1.5 } else { 0.0 };
            scored.push((words + digits + i as f64 * 0.2, i, format!("{who}: {sent}")));
        }
    }
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut top: Vec<(usize, String)> = scored.into_iter().take(3).map(|(_, i, t)| (i, t)).collect();
    top.sort_by_key(|x| x.0);
    top.into_iter().map(|x| x.1).collect::<Vec<_>>().join(". ")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tags_and_summaries_describe_the_conversation() {
        assert!(sentiment("Thanks, this is great!") > 0.3);
        assert!(sentiment("This is terrible, I want a refund") < -0.3);
        assert!(sentiment("not good") < 0.0);
        assert_eq!(intent("hey how much for a large pizza?", &default_intents()).unwrap().0, "pricing");
        assert_eq!(intent("Can I talk to a real person", &default_intents()).unwrap().0, "human");
        assert!(intent("the weather is nice", &default_intents()).is_none());
        let h = vec![json!(["SMS", "Hi, can I book a table for 4 at 7pm Friday?"]), json!(["Sent", "Yes, booked for 4 at 7pm."]), json!(["SMS", "ok"])];
        let sum = summary(&h);
        assert!(sum.contains("Them: Hi, can I book a table for 4 at 7pm Friday") && sum.contains("Me: Yes, booked"), "{sum}");
    }
}
