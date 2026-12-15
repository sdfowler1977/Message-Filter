use super::*;
use std::collections::BTreeSet;
fn features(text: &str) -> BTreeSet<String> {
    let clean = signature(text);
    let words: Vec<_> = clean
        .split(|ch: char| !ch.is_alphabetic())
        .filter(|w| {
            w.len() > 2
                && !matches!(
                    *w,
                    "your"
                        | "the"
                        | "and"
                        | "for"
                        | "are"
                        | "you"
                        | "this"
                        | "that"
                        | "from"
                        | "have"
                        | "was"
                        | "has"
                        | "with"
                )
        })
        .take(96)
        .collect();
    let mut result: BTreeSet<_> = words.iter().map(|w| w.to_string()).collect();
    for pair in words.windows(2) {
        result.insert(pair.join(" "));
    }
    result
}
// Weighted nearest neighbours from the user's own corrected templates.
// Agreement describes neighbours, not a calibrated probability of spam.
pub fn similar(rules: &[Rule], body: &str) -> Option<V> {
    if !rules.iter().any(|r| r.kind == "Learned") {
        return None;
    }
    let query = features(body);
    if query.len() < 5 {
        return None;
    }
    let mut scores = [0.0f64; 5];
    let mut counts = [0usize; 5];
    for rule in rules.iter().rev().filter(|r| r.kind == "Learned").take(512) {
        let example = features(&rule.text);
        let overlap = query.intersection(&example).count();
        if overlap < 5 {
            continue;
        }
        let similarity = 2.0 * overlap as f64 / (query.len() + example.len()) as f64;
        if similarity >= 0.58 {
            scores[rule.cat] += similarity.powi(4);
            counts[rule.cat] += 1;
        }
    }
    let (cat, weight) = scores
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))?;
    let agreement = weight / scores.iter().sum::<f64>();
    if counts[cat] < 2 || agreement < 0.8 {
        return None;
    }
    let mut result = decision(
        cat,
        &format!(
            "{} similar corrections · {:.0}% agreement",
            counts[cat],
            100.0 * agreement
        ),
        false,
    );
    result["agreement"] = json!(agreement);
    Some(result)
}
pub fn suggestion(m: &V, rows: &[V]) -> Result<V, String> {
    let body = fold(s(&m[1]));
    let words: Vec<_> = body.split_whitespace().take(85).collect();
    let history: Vec<_> = rows
        .iter()
        .take(500)
        .map(|r| (fold(s(&r[1])), r[2] == 4))
        .collect();
    let mut best = None;
    for size in 2..=6 {
        for w in words.windows(size) {
            let phrase = w.join(" ");
            if phrase.len() < 10
                || phrase.len() > 85
                || phrase.chars().any(|c| c.is_numeric() || c == '@')
                || phrase.contains("://")
            {
                continue;
            }
            let signal = [
                "prize",
                "reward",
                "claim",
                "verify",
                "click",
                "toll",
                "payment",
                "suspended",
                "refund",
                "address",
                "urgent",
                "offer",
                "fee",
                "unpaid",
                "cash",
                "limited",
                "winner",
                "reply",
                "gift",
                "credit",
                "promo",
                "profit",
                "wallet",
                "crypto",
                "account",
                "delivery",
                "package",
                "transfer",
                "bonus",
            ]
            .iter()
            .filter(|t| phrase.contains(**t))
            .count();
            let mut hits = 0;
            let mut misses = 0;
            for (text, junk) in &history {
                if *text != body && text.contains(&phrase) {
                    if *junk {
                        hits += 1
                    } else {
                        misses += 1
                    }
                }
            }
            if signal == 0 && hits == 0 {
                continue;
            }
            let score = hits * 12 - misses * 20 + signal as i32 * 6 - (size as i32 - 4).abs();
            if score > 0 && best.as_ref().is_none_or(|(v, _)| score > *v) {
                best = Some((score, phrase))
            }
        }
    }
    best.map(|(_, p)| json!(["Phrase", p, 4])).ok_or_else(|| {
        "No distinctive junk phrase found. Correct the category or review the sender instead."
            .into()
    })
}
