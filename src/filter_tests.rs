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

#[test]
fn recruiting_requires_context_and_respects_edits() {
    let ad = "Hiring delivery staff! Apply today. Paid training and benefits package.";
    assert_eq!(text(ad, json!([]), json!({}))["category"], 1);
    let junk = json!({});
    for body in [
        ad,
        "Recruiter here. Would you be interested in a new role?",
        "Open positions nearby. Text STOP to unsubscribe.",
        "Our staffing agency saw your resume.",
    ] {
        let d = text(body, json!([]), junk.clone());
        assert_eq!(d["category"], 1, "{body}");
        assert_eq!(d["recruiting"], true);
    }
    for opts in [
        json!({"recruiting":false}),
        json!({"paused":{"jobs":true}}),
        json!({"terms":{"outreach":""}}),
        json!({"automatic":false}),
    ] {
        assert_eq!(text("Hiring! Apply now", json!([]), opts)["category"], 0);
    }
    let edited = json!({"terms":{"jobs":"open roles","outreach":"send bio"}});
    assert_eq!(
        text("Open roles. Send bio.", json!([]), edited.clone())["category"],
        1
    );
    assert_eq!(text("Hiring. Apply now", json!([]), edited)["category"], 0);
    assert_eq!(
        text(ad, json!([["Trust", "3125550103", 0]]), junk)["category"],
        0
    );
}

#[test]
fn recruiting_keeps_payment_and_interview_protections() {
    for (msg, cat) in [
        ("Is your department hiring?", 0),
        ("My recruiter called.", 0),
        ("Did you apply for the job?", 0),
        ("Paid the rent.", 3),
        (
            "Your interview is tomorrow. Recruiter alerts. Reply STOP.",
            2,
        ),
        ("Thanks for applying. Hiring updates. Text STOP.", 2),
        ("Recruiter login code is 1234. Reply STOP.", 2),
        ("Card ending 1234 paid the recruiter. Reply STOP.", 3),
        ("Recruiter appointment reminder. Reply STOP.", 2),
        ("Recruiter here, claim your prize! Apply now.", 4),
    ] {
        assert_eq!(text(msg, json!([]), json!({}))["category"], cat, "{msg}");
    }
}

#[test]
fn mms_text_obeys_rules_in_preview_and_history() {
    let rows = json!([
        ["3125550182", "Now hiring! Apply today", 0, 0, "MMS"],
        ["Private", "Your interview is tomorrow", 0, 0, "MMS"]
    ]);
    let mut req = json!({"op":"audit","rows":rows,"filters":{}});
    let audit = run(&req).unwrap();
    assert_eq!(audit["counts"], json!([0, 1, 1, 0, 0]));
    assert_eq!(audit["recruiting"], 1);
    assert!(!audit.to_string().contains("Private"));
    req["op"] = json!("areas");
    assert_eq!(run(&req).unwrap()[0]["sales"], 1);
    req["op"] = json!("batch");
    req["filters"] = json!({});
    req["rules"] = json!([["Area", "312", 4]]);
    let batch = run(&req).unwrap();
    assert_eq!(batch[0]["category"], 4);
    assert_eq!(batch[0]["contentCategory"], "Promotion");
    assert_eq!(batch[1]["category"], 2);
}
