use super::{json, run, V};

// Examples are inputs only, never rules or inbox records.
pub(super) fn samples(request: &V) -> Result<V, String> {
    let mut results = Vec::new();
    for (label, sender, text) in [
        (
            "Health pitch",
            "Marketplace",
            "Healthcare plans for sale. Get a free quote today. Reply STOP to opt out.",
        ),
        (
            "Clinic",
            "Clinic",
            "Healthcare appointment reminder for tomorrow. Reply STOP to unsubscribe.",
        ),
        (
            "Tree service",
            "Local services",
            "Tree trimming available this week. Free estimate! Text STOP to end.",
        ),
        (
            "Bank",
            "Bank",
            "Payment received on your card ending 1234. Reply STOP to opt out.",
        ),
        ("Personal", "Friend", "Can you stop for coffee after work?"),
        (
            "Scam",
            "Unknown",
            "Claim your prize at https://example.invalid",
        ),
    ] {
        let sms = run(
            &json!({"op":"classify","rules":request["rules"],"filters":request["filters"],
            "attack":request["attack"],"message":[sender,text]}),
        )?;
        results.push(json!({"title":label,"sender":sender,"body":text,"sms":sms}));
    }
    Ok(V::Array(results))
}
