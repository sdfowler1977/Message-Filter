use super::{json, run, V};

// The same synthetic examples drive the phone's Test panel and desktop checks.
// They deliberately use current preferences and never touch the user's inbox.
pub(super) fn samples(request: &V) -> Result<V, String> {
    let mut results = Vec::new();
    for (label, sender, text) in [
        (
            "702 · Code",
            "+1 (702) 555-0143",
            "Your verification code is 638251",
        ),
        ("813 · Hello", "8135550111", "Dinner tomorrow?"),
        ("813 · Bank", "8135550111", "Payment received"),
        (
            "Scam",
            "4155550183",
            "Claim your prize at https://example.invalid",
        ),
        ("Personal", "4155550183", "Coffee after work?"),
        ("Short code", "48293", "Your login code is 41082"),
    ] {
        let sms = run(
            &json!({"op":"classify","rules":request["rules"],"attack":request["attack"],
            "message":[sender,text]}),
        )?;
        let call = run(&json!({"op":"call","rules":request["rules"],"number":sender}))?;
        results.push(json!({"title":label,"sender":sender,"body":text,"sms":sms,"call":call}));
    }
    Ok(V::Array(results))
}
