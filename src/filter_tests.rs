use super::*;

fn text(body: &str, rules: V, filters: V) -> V {
    run(&json!({"op":"classify","message":["+1 312 555 0103", body], "rules":rules,"filters":filters})).unwrap()
}

#[test]
fn areas_are_opt_in_and_can_be_paused() {
    for code in ["702", "813", "312"] {
        let number = format!("+1 ({code}) 555-0141");
        let mut v = json!({"op":"classify","message":[number,"Lunch?"]});
        assert_eq!(run(&v).unwrap()["category"], 0);
        v["rules"] = json!([["Area", code, 4]]);
        assert_eq!(run(&v).unwrap()["category"], 4);
        v["filters"] = json!({"areas":false});
        assert_eq!(run(&v).unwrap()["category"], 0);
        v["message"][1] = json!("Payment received");
        assert_eq!(run(&v).unwrap()["category"], 3);
    }
}

#[test]
fn stop_is_weak_evidence_and_a_personal_message_is_not_an_offer() {
    for body in [
        "Please stop for milk",
        "Reply STOP",
        "Reply 'STOP' to opt out",
        "Text STOP to unsubscribe",
        "STOP to end",
    ] {
        assert_eq!(
            text(body, json!([]), json!({"junkOffers":true}))["category"],
            0,
            "{body}"
        );
    }
    let sale = "Get a free quote. Reply \"STOP\" to opt-out.";
    assert_eq!(text(sale, json!([]), json!({}))["category"], 1);
    assert_eq!(
        text(sale, json!([]), json!({"junkOffers":true}))["category"],
        4
    );
    assert_eq!(
        text(
            sale,
            json!([]),
            json!({"junkOffers":true,"paused":{"optOut":true}})
        )["category"],
        1
    );
}

#[test]
fn protect_alerts_even_if_keyword_and_offer_are_present() {
    let rules = json!([["Keyword", "healthcare", 4], ["Keyword", "stop", 4]]);
    for (body, expected) in [
        ("Your healthcare appointment is at 8. Reply STOP.", 2),
        (
            "Healthcare prescription refill ready. Text STOP to opt out",
            2,
        ),
        (
            "Your verification code is 334455. Reply STOP to unsubscribe.",
            2,
        ),
        ("Bank alert: purchase of $34. Reply STOP.", 3),
        (
            "Card ending 4411 charged $19.50. Get a free quote. Reply STOP.",
            3,
        ),
    ] {
        assert_eq!(
            text(body, rules.clone(), json!({"junkOffers":true}))["category"],
            expected,
            "{body}"
        );
        assert_eq!(
            text(body, rules.clone(), json!({"protect":false}))["category"],
            4
        );
    }
}

#[test]
fn keyword_and_lead_are_distinct_and_customizable() {
    let rules = json!([["Lead", "healthcare", 4], ["Keyword", "tree trimming", 4]]);
    for (body, expected) in [
        ("Your healthcare options", 0),
        ("Healthcare options. Reply STOP", 4),
        ("HealthCare options. Get a free quote", 4),
        ("TREE-TRIMMING available", 4),
        ("Street trimming done", 0),
        ("tree trimmings", 0),
    ] {
        assert_eq!(
            text(body, rules.clone(), json!({}))["category"],
            expected,
            "{body}"
        );
    }
    assert_eq!(
        text("tree trimming", rules.clone(), json!({"keywords":false}))["category"],
        0
    );
    assert_eq!(
        text(
            "healthcare · send END",
            rules.clone(),
            json!({"terms":{"optOut":"send end"}})
        )["category"],
        4
    );
    assert_eq!(
        text(
            "healthcare · reply STOP",
            rules.clone(),
            json!({"terms":{"optOut":"send end"}})
        )["category"],
        0
    );
    assert_eq!(
        text(
            "healthcare · flash sale",
            rules,
            json!({"terms":{"offers":""}})
        )["category"],
        0
    );
    assert!(run(&json!({"op":"validate","rule":["Keyword","....",4]})).is_err());
}

#[test]
fn lists_can_be_replaced_or_paused_without_affecting_personal_rules() {
    assert_eq!(
        text("Claim your prize", json!([]), json!({"automatic":false}))["category"],
        0
    );
    assert_eq!(
        text(
            "Claim your prize",
            json!([["Keyword", "prize", 1]]),
            json!({"automatic":false})
        )["category"],
        1
    );
    assert_eq!(
        text(
            "Your booking number",
            json!([]),
            json!({"terms":{"service":"Booking number"}})
        )["category"],
        2
    );
    let rules = json!([["Learned", "coffee #", 4]]);
    assert_eq!(text("coffee 123", rules.clone(), json!({}))["category"], 4);
    assert_eq!(
        text("coffee 123", rules, json!({"learning":false}))["category"],
        0
    );
    assert_eq!(
        text(
            "Claim your prize. Reply STOP.",
            json!([["Trust", "3125550103", 0]]),
            json!({})
        )["category"],
        0
    );
}

#[test]
fn preview_batch_history_and_single_classification_use_the_same_options() {
    let v = json!({"op":"preview","rows":[["3125550103","Healthcare. Send END"],["3125550103","Healthcare appointment. Send END"]],
        "rule":["Lead","healthcare",4],"filters":{"terms":{"optOut":"send end"}}});
    let mut batch = v.clone();
    batch["op"] = json!("batch");
    batch["rules"] = json!([v["rule"]]);
    let preview = run(&v).unwrap();
    assert_eq!(preview, run(&batch).unwrap());
    assert_eq!(preview[0]["category"], 4);
    assert_eq!(preview[1]["category"], 2);
    batch["op"] = json!("areas");
    assert_eq!(run(&batch).unwrap()[0]["junk"], 1);
    batch["filters"]["keywords"] = json!(false);
    assert_eq!(run(&batch).unwrap()[0]["junk"], 0);
}
