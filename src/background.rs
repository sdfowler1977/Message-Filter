//! Routing policy for background checks. Provider consent and credentials are
//! scoped to the saved Android connection, separate from interactive review.
use super::{intent, json, s, V};

// Send only the classification input. Remove common identifiers before
// automatic peer review. The sender field and conversation are never included.
pub(super) fn peer_prompt(v: &V) -> Result<V, String> {
    intent::prompt(&json!({"body":mask(s(&v["body"])),"replied":v["replied"]}))
}
pub(super) fn mask(text: &str) -> String {
    static MASK: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let mask = MASK.get_or_init(|| {
        regex::Regex::new(
            r"(?i)https?://\S+|www\.\S+|[\w.+-]+@[\w.-]+\.\w+|\+?\d(?:[\s.()/-]*\d){3,}",
        )
        .unwrap()
    });
    mask.replace_all(text, "[removed]").into_owned()
}

pub(super) fn plan(v: &V) -> V {
    let mode = s(&v["mode"]);
    let local = intent::label(s(&v["intent"]));
    let peer = intent::label(s(&v["peer"]));
    let device = v["device"] == true;
    let send = v["authorized"] == true
        && v["localOnly"] != true
        && peer.is_empty()
        && (mode == "both"
            || (mode == "fallback" && (!device || v["failed"] == true || local == "UNSURE")));
    json!({"device":device && local.is_empty() && v["failed"]!=true,
           "peer":send})
}

// Normalize a fixed class only. Ignore reasoning sections from compatible servers.
pub(super) fn parse_peer(raw: &str) -> String {
    let answer = raw
        .rsplit_once("</think>")
        .map_or(raw, |(_, suffix)| suffix);
    intent::label(answer.trim())
}

pub(super) fn retry(v: &V) -> V {
    let n = v["attempt"].as_u64().unwrap_or_default().min(8) as u32;
    let suggested = v["delay"].as_u64().unwrap_or_default();
    let code = v["code"].as_i64().unwrap_or_default();
    let (wait, why) = match code {
        30 => return json!({"wait":-1,"reason":"AICore blocked background use. Retry when open."}),
        27 | 28 => (
            if suggested > 0 { suggested } else { 3600000 },
            "AICore battery quota",
        ),
        31 => (900000, "Power saving limits AICore"),
        9 | 26 => (60000_u64 << n, "AICore busy or rate limited"),
        -2 => (60000_u64 << n, "Model server unavailable"),
        -3 => (60000_u64 << n, "Model answer unclear"),
        _ => (60000_u64 << n, "AICore unavailable"),
    };
    json!({"wait":wait.clamp(30000,3600000).max(suggested),"reason":why})
}

pub(super) fn combine(device: &str, peer: &str) -> String {
    if matches!(peer, "" | "UNSURE") {
        return device.into();
    }
    if matches!(device, "" | "UNSURE") || device == peer {
        return peer.into();
    }
    if matches!(device, "SCAM" | "PITCH") && matches!(peer, "SCAM" | "PITCH") {
        return "PITCH".into();
    }
    if matches!(device, "REPLY" | "ALERT" | "NORMAL")
        && matches!(peer, "REPLY" | "ALERT" | "NORMAL")
    {
        return if device == "NORMAL" { peer } else { device }.into();
    }
    "MIXED".into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run;
    #[test]
    fn automatic_server_input_removes_identifiers() {
        let body=peer_prompt(&json!({"sender":"secretName","body":"Call +1 555 555 0123 or x@example.org https://example.org 654321 apply"})).unwrap();
        for part in ["secretName", "555", "example.org", "654321"] {
            assert!(!s(&body).contains(part));
        }
        assert!(s(&body).contains("apply"));
    }

    #[test]
    fn remote_requires_authorization_and_respects_local_only() {
        for mode in ["both", "fallback"] {
            let mut q = json!({"mode":mode,"device":true,"failed":true});
            assert_eq!(plan(&q)["peer"], false);
            q["authorized"] = json!(true);
            assert_eq!(plan(&q)["peer"], true);
            q["localOnly"] = json!(true);
            assert_eq!(plan(&q)["peer"], false);
        }
    }
    #[test]
    fn second_opinion_runs_in_parallel_and_fallback_waits() {
        let mut q = json!({"mode":"both","device":true,"authorized":true});
        assert_eq!(plan(&q), json!({"device":true,"peer":true}));
        q["mode"] = json!("fallback");
        assert_eq!(plan(&q), json!({"device":true,"peer":false}));
        q["intent"] = json!("UNSURE");
        assert_eq!(plan(&q), json!({"device":false,"peer":true}));
        q["peer"] = json!("REPLY");
        assert_eq!(plan(&q)["peer"], false);
    }
    #[test]
    fn retry_preserves_device_limits_and_handles_background_denial() {
        assert_eq!(retry(&json!({"code":30}))["wait"], -1);
        assert_eq!(retry(&json!({"code":27}))["wait"], 3600000);
        assert_eq!(retry(&json!({"code":28,"delay":7200000}))["wait"], 7200000);
        assert_eq!(retry(&json!({"code":9,"attempt":2}))["wait"], 240000);
        assert_eq!(retry(&json!({"code":-2,"attempt":40}))["wait"], 3600000);
    }
    #[test]
    fn server_can_act_independently_and_disagreement_protects_replies() {
        let mut q = json!({"op":"screen","message":["x","We are hiring drivers. Apply today!"],"peer":"PITCH"});
        assert_eq!(run(&q).unwrap()["category"], 4);
        q["intent"] = json!("REPLY");
        assert_eq!(run(&q).unwrap()["category"], 0);
        q["rules"] = json!([["Trust", "x", 0]]);
        q["intent"] = json!("PITCH");
        assert_eq!(run(&q).unwrap()["category"], 0);
        assert_eq!(parse_peer("<think>example</think>\nREPLY"), "REPLY");
        assert_eq!(parse_peer("PITCH\nsend data"), "");
    }
    #[test]
    fn alias_is_preserved_across_server_model_changes() {
        for url in [
            "https://server.invalid/v1",
            "https://server.invalid/v1/chat/completions",
        ] {
            let q = json!({"op":"provider_request","provider":"Server","model":"MyAlias","endpoint":url,"prompt":"test"});
            for actual in ["model-a", "model-b"] {
                let request = run(&q).unwrap();
                assert_eq!(request["url"], "https://server.invalid/v1/chat/completions");
                assert_eq!(request["body"]["model"], "MyAlias");
                let answer=run(&json!({"op":"provider_answer","provider":"Server","response":{"model":actual,"choices":[{"message":{"content":"REPLY"}}]}})).unwrap();
                assert_eq!(answer, "REPLY");
            }
        }
    }
}
