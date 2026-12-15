//! Read-only comparison of current and temporary rules. Only counters leave this module.
use super::{classify, fold, json, signals, Filters, Rule, V};

pub(super) fn summary(
    rows: &[V],
    mut rules: Vec<Rule>,
    filters: &Filters,
    keywords: &str,
) -> Result<V, String> {
    let mut counts = [0usize; 5];
    let mut opt_out = [0usize; 5];
    let mut recruiting = 0;
    let mut matched = 0;
    let mut keyword_junk = 0;
    let mut lead_junk = 0;
    let mut existing_junk = 0;
    let original = rules.len();
    for term in keywords
        .split([',', '\n'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        rules.push(Rule::parse(&json!(["Keyword", term, 4]))?);
    }
    for row in rows {
        let current = classify(&rules[..original], filters, row);
        let category = current["category"].as_u64().ok_or("Missing category")? as usize;
        counts[category] += 1;
        if current["recruiting"] == true {
            recruiting += 1;
        }
        let body = fold(super::s(&row[1]));
        let words = signals::words(&body);
        let stop = filters.contains("optOut", &body, &words);
        if stop {
            opt_out[category] += 1;
        }
        if !rules[original..]
            .iter()
            .any(|r| signals::whole(&words, &r.text))
        {
            continue;
        }
        matched += 1;
        if category == 4 {
            existing_junk += 1;
        } else if filters.active("Keyword") && classify(&rules, filters, row)["category"] == 4 {
            keyword_junk += 1;
            // Lead uses the same keyword comparison plus a sales or opt-out signal.
            if stop || filters.contains("offers", &body, &words) {
                lead_junk += 1;
            }
        }
    }
    Ok(
        json!({"total":rows.len(),"counts":counts,"optOut":opt_out,"matched":matched,
        "existingJunk":existing_junk,"keywordJunk":keyword_junk,"leadJunk":lead_junk,
        "recruiting":recruiting,"keywordsEnabled":filters.active("Keyword")}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run;

    #[test]
    fn comparisons_count_messages_once_and_never_return_personal_fields() {
        let rows = json!([
            ["PrivateSender", "Healthcare offer. Reply STOP. PrivateText"],
            ["PrivateSender", "Healthcare appointment. Reply STOP."],
            ["PrivateSender", "Healthcare plans"],
            ["PrivateSender", "Payment received. Text STOP."],
            ["PrivateSender", "Claim your prize with healthcare"],
        ]);
        let report =
            run(&json!({"op":"audit","rows":rows,"keywords":"healthcare,healthcare plans"}))
                .unwrap();
        assert_eq!(report["counts"], json!([2, 0, 1, 1, 1]));
        assert_eq!(report["optOut"], json!([1, 0, 1, 1, 0]));
        assert_eq!(report["matched"], 4);
        assert_eq!(report["existingJunk"], 1);
        assert_eq!(report["keywordJunk"], 2);
        assert_eq!(report["leadJunk"], 1);
        assert!(!report.to_string().contains("Private"));
        assert!(!report.to_string().contains("healthcare"));
        for (kind, field) in [("Lead", "leadJunk"), ("Keyword", "keywordJunk")] {
            let preview =
                run(&json!({"op":"preview","rows":rows,"rule":[kind,"healthcare",4]})).unwrap();
            let junk = preview
                .as_array()
                .unwrap()
                .iter()
                .filter(|r| r["category"] == 4)
                .count();
            assert_eq!(junk - 1, report[field].as_u64().unwrap() as usize);
        }
    }

    #[test]
    fn respects_trust_pauses_and_custom_opt_out_terms() {
        let mut req = json!({"op":"audit","rows":[["sender","topic end"],["trusted","topic end"]],
            "keywords":"topic","rules":[["Trust","trusted",0]],"filters":{"terms":{"optOut":"end"}}});
        let report = run(&req).unwrap();
        assert_eq!(report["leadJunk"], 1);
        assert_eq!(report["keywordJunk"], 1);
        req["filters"]["keywords"] = json!(false);
        assert_eq!(run(&req).unwrap()["keywordJunk"], 0);
        assert_eq!(run(&json!({"op":"audit","rows":[]})).unwrap()["total"], 0);
        assert!(run(&json!({"op":"audit","rows":[[null,0]]})).is_err());
    }
}
