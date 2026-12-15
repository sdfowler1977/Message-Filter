use super::*;

fn policy() -> V {
    json!([
        ["Area", "702", 4],
        ["Calls", "702", 2],
        ["Area", "813", 1],
        ["Calls", "813", 1],
        ["Area", "415", 0]
    ])
}

fn decide(n: &str, body: &str) -> V {
    run(&json!({"op":"classify","message":[n,body],"rules":policy()})).unwrap()
}

fn screen(n: &str) -> V {
    run(&json!({"op":"call","number":n,"rules":policy()})).unwrap()["action"].clone()
}

#[test]
fn content_survives_area_block() {
    for n in [
        "+1 (702) 555-0143",
        "17025550143",
        "702.555.0143",
        "7025550143",
    ] {
        let d = decide(n, "Your verification code is 638251");
        assert_eq!(d["category"], 4);
        assert_eq!(d["contentCategory"], "Notification");
        assert_eq!(screen(n), "Reject");
    }
}

#[test]
fn area_allow_does_not_bypass_content() {
    assert_eq!(decide("4155550100", "Lunch?")["category"], 0);
    assert_eq!(decide("4155550100", "You won a prize!")["category"], 4);
    assert_eq!(screen("4155550100"), "Ring");
}

#[test]
fn sales_risk_preserves_specific_categories() {
    for (body, category) in [
        ("Hello", 1),
        ("Payment received", 3),
        ("Your code is 999", 2),
        ("Claim your prize", 4),
    ] {
        assert_eq!(decide("8135550111", body)["category"], category);
    }
    assert_eq!(screen("8135550111"), "Silence");
}

#[test]
fn area_matching_is_limited_to_phone_numbers() {
    for n in [
        "+447025550143",
        "702",
        "170255501234",
        "702-055-1212",
        "Store702",
        "",
        "911",
        "7025550143 ext 4",
    ] {
        assert_eq!(decide(n, "Dinner tomorrow?")["category"], 0);
        assert_eq!(screen(n), "Ring");
    }
    let d = run(&json!({"op":"classify","rules":policy(),"message":["7025550100","Hi","chat"]}))
        .unwrap();
    assert_eq!(d["category"], 0);
}

#[test]
fn exact_exception_covers_both_channels() {
    let mut rules = policy();
    rules
        .as_array_mut()
        .unwrap()
        .push(json!(["Trust", "+17025550111", 0]));
    assert_eq!(
        run(&json!({"op":"call","number":"7025550111","rules":rules})).unwrap()["action"],
        "Ring"
    );
    assert_eq!(
        run(&json!({"op":"classify","message":["7025550111","Hi"],"rules":rules})).unwrap()
            ["category"],
        0
    );
    assert_eq!(
        run(&json!({"op":"call","number":"7025550112","rules":rules})).unwrap()["action"],
        "Reject"
    );
}

#[test]
fn bad_pattern_does_not_poison_next_request() {
    let invalid = process(r#"{"op":"validate","rule":["Pattern","(",4]}"#);
    assert!(serde_json::from_str::<V>(&invalid).unwrap()["error"].is_string());
    assert_eq!(screen("7025550111"), "Reject");
}

#[test]
fn batch_keeps_input_order() {
    let rows: Vec<_> = (0..512)
        .map(|i| {
            json!([
                if i % 2 == 0 {
                    "8135550123"
                } else {
                    "7025550123"
                },
                format!("test {i}")
            ])
        })
        .collect();
    let req = json!({"op":"batch","rules":policy(),"rows":rows});
    let results = run(&req).unwrap();
    assert_eq!(results.as_array().unwrap().len(), 512);
    assert_eq!(results, run(&req).unwrap());
    for i in 0..512 {
        assert_eq!(results[i]["category"], if i % 2 == 0 { 1 } else { 4 });
    }
}
