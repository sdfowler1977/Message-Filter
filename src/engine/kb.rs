//! C5: a local knowledge base for typed entries and .txt/.md/.csv files. BM25 over
//! folded words with light stemming; no network and no model needed.
use super::matcher::fold;
use serde_json::{json, Value as V};
use std::collections::HashMap;

fn s(v: &V) -> &str {
    v.as_str().unwrap_or("")
}
const STOP: [&str; 24] = ["the", "a", "an", "is", "are", "you", "your", "i", "to", "of", "do", "does", "what", "and", "or", "in", "on", "for", "it", "me", "my", "we", "be", "at"];
fn terms(x: &str) -> Vec<String> {
    fold(x)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !STOP.contains(w))
        .map(|w| {
            let w = w.strip_suffix("ing").filter(|r| r.len() > 3).or_else(|| w.strip_suffix("es").filter(|r| r.len() > 3)).or_else(|| w.strip_suffix('s').filter(|r| r.len() > 2)).unwrap_or(w);
            w.to_string()
        })
        .collect()
}

/// Splits pasted or imported text into 300–800 character chunks with a little overlap.
/// CSV rows become question/answer pairs when they have two columns.
pub fn chunk(name: &str, text: &str) -> Vec<V> {
    let mut out = vec![];
    if name.to_lowercase().ends_with(".csv") {
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            let cols: Vec<&str> = line.splitn(2, ',').map(|c| c.trim().trim_matches('"')).collect();
            let header = out.is_empty() && matches!(cols[0].to_lowercase().as_str(), "question" | "q" | "title" | "keyword") && cols.len() == 2 && matches!(cols[1].to_lowercase().as_str(), "answer" | "a" | "reply" | "response");
            if cols.len() == 2 && !cols[0].is_empty() && !header {
                out.push(json!({"title":cols[0],"answer":cols[1],"text":format!("{} {}", cols[0], cols[1])}));
            }
        }
        return out;
    }
    let mut buf = String::new();
    let mut title = name.to_string();
    for para in text.split("\n\n").map(str::trim).filter(|p| !p.is_empty()) {
        if let Some(h) = para.strip_prefix('#') {
            title = h.trim_start_matches('#').trim().lines().next().unwrap_or(name).to_string();
        }
        if buf.len() + para.len() > 800 && buf.len() >= 300 {
            out.push(json!({"title":title,"answer":buf.trim(),"text":buf.trim()}));
            let tail: String = buf.chars().rev().take(80).collect::<Vec<_>>().into_iter().rev().collect();
            buf = tail;
        }
        buf.push_str(para);
        buf.push_str("\n\n");
        while buf.len() > 800 {
            let cut = buf.char_indices().map(|(i, _)| i).take_while(|i| *i <= 800).last().unwrap_or(800);
            let piece: String = buf[..cut].to_string();
            out.push(json!({"title":title,"answer":piece.trim(),"text":piece.trim()}));
            buf = buf[cut.saturating_sub(80)..].to_string();
        }
    }
    if !buf.trim().is_empty() {
        out.push(json!({"title":title,"answer":buf.trim(),"text":buf.trim()}));
    }
    out
}

/// Entries {id, title, answer, text}; returns the best k with a 0..1 score.
pub fn search(entries: &[V], query: &str, k: usize) -> Vec<V> {
    let q = terms(query);
    if q.is_empty() || entries.is_empty() {
        return vec![];
    }
    let docs: Vec<Vec<String>> = entries.iter().map(|e| terms(&format!("{} {} {}", s(&e["title"]), s(&e["title"]), s(&e["text"])))).collect();
    let n = docs.len() as f64;
    let avg = docs.iter().map(Vec::len).sum::<usize>() as f64 / n.max(1.0);
    let mut df: HashMap<&str, f64> = HashMap::new();
    for d in &docs {
        let mut seen: Vec<&str> = d.iter().map(String::as_str).collect();
        seen.sort();
        seen.dedup();
        for t in seen {
            *df.entry(t).or_default() += 1.0;
        }
    }
    let (k1, b) = (1.2, 0.75);
    let mut scored: Vec<(f64, usize)> = docs
        .iter()
        .enumerate()
        .map(|(i, d)| {
            let len = d.len() as f64;
            let score: f64 = q
                .iter()
                .map(|t| {
                    let tf = d.iter().filter(|w| *w == t).count() as f64;
                    if tf == 0.0 {
                        return 0.0;
                    }
                    let idf = ((n - df[t.as_str()] + 0.5) / (df[t.as_str()] + 0.5) + 1.0).ln();
                    idf * tf * (k1 + 1.0) / (tf + k1 * (1.0 - b + b * len / avg.max(1.0)))
                })
                .sum();
            (score, i)
        })
        .filter(|(sc, _)| *sc > 0.0)
        .collect();
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    // Normalize by the best possible score for this query (all terms present).
    let covered = |i: usize| q.iter().filter(|t| docs[i].contains(t)).count() as f64 / q.len() as f64;
    scored
        .into_iter()
        .take(k)
        .map(|(sc, i)| {
            let mut e = entries[i].clone();
            e["score"] = json!((covered(i) * 0.7 + (sc / (sc + 2.0)) * 0.3 * 10.0 / 10.0).min(1.0));
            e["bm25"] = json!(sc);
            e
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn knowledge_search_ranks_the_right_entry_and_csv_imports_pairs() {
        let kb = chunk("faq.csv", "What are your hours?,We are open 9 to 5 Monday to Friday\nDo you deliver?,Yes we deliver within 5 miles\nParking,Free parking behind the shop");
        assert_eq!(kb.len(), 3);
        let hit = &search(&kb, "when are you open, what hours", 1)[0];
        assert!(s(&hit["answer"]).contains("9 to 5"));
        assert!(hit["score"].as_f64().unwrap() > 0.4);
        assert!(s(&search(&kb, "is there parking", 1)[0]["answer"]).contains("Free parking"));
        assert!(search(&kb, "xylophone", 1).is_empty());
        let long = (0..40).map(|i| format!("Paragraph {i} about returns and refunds policy details here.")).collect::<Vec<_>>().join("\n\n");
        let chunks = chunk("policy.md", &format!("# Returns\n\n{long}"));
        assert!(chunks.len() > 1 && chunks.iter().all(|c| s(&c["text"]).len() <= 820));
        assert_eq!(chunks[0]["title"], "Returns");
    }
}
