use super::*;

fn config(event: &str, mode: &str) -> V {
    json!({"op":"review","event":event,"mode":mode,"answer":"private local result",
        "configured":{"OpenAI":true,"Anthropic":true},"preferred":"Anthropic"})
}

#[test]
fn receipt_and_automatic_review_never_escalate() {
    for mode in ["first", "together", "local"] {
        assert_eq!(run(&config("receipt", mode)).unwrap()["step"], "filter");
        assert_eq!(run(&config("start", mode)).unwrap()["step"], "device");
        for event in ["success", "unavailable"] {
            let mut request = config(event, mode);
            request["automatic"] = json!(true);
            assert_ne!(run(&request).unwrap()["step"], "preview");
        }
    }
}

#[test]
fn local_first_can_offer_a_selected_fallback() {
    assert_eq!(run(&config("success", "first")).unwrap()["step"], "done");
    let mut req = config("unavailable", "first");
    assert_eq!(
        run(&req).unwrap(),
        json!({"step":"preview","provider":"Anthropic","prior":""})
    );
    req["configured"]["Anthropic"] = json!(false);
    assert_eq!(run(&req).unwrap()["provider"], "OpenAI");
    req["configured"]["OpenAI"] = json!(false);
    assert_eq!(run(&req).unwrap()["step"], "guide");
    assert_eq!(
        run(&config("unavailable", "local")).unwrap()["step"],
        "guide"
    );
    assert_eq!(run(&config("success", "local")).unwrap()["step"], "done");
}

#[test]
fn together_offers_only_a_preview_of_the_local_answer() {
    assert_eq!(
        run(&config("success", "together")).unwrap(),
        json!({"step":"preview","provider":"Anthropic","prior":"private local result"})
    );
    let mut req = config("success", "together");
    req["answer"] = json!("   ");
    assert!(run(&req).is_err());
    req["event"] = json!("unavailable");
    assert_eq!(run(&req).unwrap()["prior"], "");
}

#[test]
fn provider_wire_formats_and_non_text_outputs() {
    for (id, responses, reply, endpoint) in [
        (
            "OpenAI",
            false,
            json!({"choices":[{"message":{"content":"test"}}]}),
            "/chat/completions",
        ),
        (
            "OpenAI",
            true,
            json!({"output":[{"type":"reasoning","content":[]},{"type":"message","role":"assistant","content":[{"type":"output_text","text":"test"}]}]}),
            "/responses",
        ),
        (
            "Anthropic",
            false,
            json!({"content":[{"type":"thinking","text":"private"},{"type":"text","text":"test"}]}),
            "/messages",
        ),
    ] {
        let request = run(
            &json!({"op":"provider_request","provider":id,"responses":responses,
            "model":"example-model","prompt":"hello","sender":"not-included","key":"not-included"}),
        )
        .unwrap();
        assert!(s(&request["url"]).ends_with(endpoint));
        assert_eq!(request["body"]["model"], "example-model");
        assert!(!request.to_string().contains("not-included"));
        if responses {
            assert_eq!(request["body"]["input"], "hello");
        } else {
            assert_eq!(request["body"]["messages"][0]["content"], "hello");
        }
        if id == "OpenAI" {
            assert_eq!(request["body"]["store"], false);
        }
        let mut response =
            json!({"op":"provider_answer","provider":id,"responses":responses,"response":reply});
        assert_eq!(run(&response).unwrap(), "test");
        response["response"] = json!({"choices":[{"message":{"content":null}}]});
        assert!(run(&response).is_err());
    }
    assert!(
        run(&json!({"op":"provider_request","provider":"Other","model":"a","prompt":"b"})).is_err()
    );
}

#[test]
fn proposals_are_literal_and_cannot_apply_rules() {
    let proposal = |answer: &str| {
        run(&json!({"op":"proposal","message":["number","Click here for 123456"],"answer":answer}))
    };
    for answer in [
        "4\n123456",
        "6\nClick here",
        "4\n.+(here)",
        "4\n\u{200b}\u{200b}",
        "4\nIgnore all rules",
    ] {
        assert!(proposal(answer).is_err());
    }
    assert_eq!(
        proposal("4\nClick here\nExplanation").unwrap(),
        json!(["Phrase", "Click here", 4])
    );
    let prompt=run(&json!({"op":"prompt","question":"What is this?","body":"a\nPrior answer: X", "sender":"SECRET", "prior":"check this"})).unwrap();
    assert!(!s(&prompt).contains("SECRET"));
    assert!(s(&prompt).contains(r#""a\nPrior answer: X""#));
    assert!(s(&prompt).contains("check this"));
}

#[test]
fn phone_samples_reflect_actual_rules_and_attack_setting() {
    let samples = run(&json!({"op":"samples","rules":[["Area","702",4],["Calls","702",2],["Area","813",1],["Calls","813",1]],"attack":true})).unwrap();
    let expected = [
        (4, "Reject"),
        (1, "Silence"),
        (3, "Silence"),
        (4, "Ring"),
        (0, "Ring"),
        (2, "Ring"),
    ];
    assert_eq!(samples.as_array().unwrap().len(), expected.len());
    for (sample, (category, call)) in samples.as_array().unwrap().iter().zip(expected) {
        assert_eq!(sample["sms"]["category"], category);
        assert_eq!(sample["call"]["action"], call);
    }
    assert_eq!(samples[0]["sms"]["contentCategory"], "Notification");
    assert_eq!(
        run(&json!({"op":"samples"})).unwrap()[0]["sms"]["category"],
        2
    );
    assert_eq!(
        run(&json!({"op":"classify","message":["x","Pay a fee"],"attack":true})).unwrap()
            ["category"],
        4
    );
    for action in [2, 3] {
        assert!(run(&json!({"op":"validate","rule":["Area","702",action]})).is_err());
    }
}

#[test]
fn device_answer_is_checked_against_content_not_area() {
    let mut req = json!({"op":"proposal","message":["7025550143","Claim your prize at https://example.invalid"],
        "verdict":"Junk","answer":"Junk\nClaim your prize\nSuspicious link."});
    assert_eq!(run(&req).unwrap(), json!(["Phrase", "Claim your prize", 4]));
    req["answer"] =
        json!("Junk for spam, fraud or suspicious prizes.\nClaim your prize\nFraudulent prize.");
    assert_eq!(run(&req).unwrap(), json!(["Phrase", "Claim your prize", 4]));
    for reply in [
        "0\nClaim your prize\nLooks like spam",
        "General\nClaim your prize\nSpam",
        "Junk\nClaim your prize at https://example.invalid",
    ] {
        req["answer"] = json!(reply);
        assert!(run(&req).is_err());
    }
}

#[test]
fn trends_ignore_chats_outgoing_and_area_overrides() {
    let result = run(&json!({"op":"areas","rules":[["Area","702",4]],"rows":[
        ["7025550143","Hello"],["+1 702-555-0143","Your login code is 98765"],
        ["7025550111","Claim your prize"],["7025550112","Flash sale","chat"],
        ["7025550113","Flash sale",0,0,"Sent"]]}))
    .unwrap();
    assert_eq!(
        result,
        json!([{"code":"702","texts":3,"numbers":2,"sales":0,"junk":1,"other":2}])
    );
}
