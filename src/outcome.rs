//! A model failure must stay visible until a usable answer or a scheduled retry.
use crate::{background, intent, json, s, V};

pub(super) fn outcome(input: &V) -> V {
    let local = intent::label(s(&input["intent"]));
    let peer = intent::label(s(&input["peer"]));
    let failed = input["serverFailed"] == true;
    let code = input["code"].as_i64().unwrap_or_default();
    let mut description = match code {
        0 if !local.is_empty() => format!("AICore {local}"),
        0 => "AICore off".into(),
        30 => "AICore blocked in background (30)".into(),
        27 if input["cooldown"] == true => "AICore quota cooldown".into(),
        n if n > 0 => format!("AICore error {n}"),
        _ => "AICore unavailable".into(),
    };
    if !peer.is_empty() {
        description.push_str(&format!(" · Server {peer}"));
    }
    if failed {
        let http = input["http"].as_u64().unwrap_or_default();
        if (100..600).contains(&http) {
            description.push_str(&format!(" · Server HTTP {http}"));
        } else if input["unclear"] == true {
            description.push_str(" · Server answer unclear");
        } else {
            description.push_str(" · Server unavailable");
        }
    }
    let pending =
        failed || (code != 0 && (peer.is_empty() || peer == "UNSURE" || input["mode"] == "both"));
    let mut next = input.clone();
    if failed && matches!(code, 0 | 30) {
        next["code"] = json!(-2);
    }
    let wait = if pending {
        background::retry(&next)["wait"].as_i64().unwrap_or(-1)
    } else {
        0
    };
    let mut note = format!("{} · {description}", s(&input["phase"]));
    if wait < 0 {
        note.push_str(" · retry on open");
    } else if wait > 0 {
        note.push_str(&format!(
            " · retry after {} min",
            wait.saturating_add(59999) / 60000
        ));
    }
    json!({"summary":description,"pending":pending,"wait":wait,"note":note})
}

pub(super) fn permission(v: &V) -> bool {
    if v["synthetic"] == true {
        return true;
    }
    !s(&v["binding"]).is_empty()
        && v["binding"] == v["current"]
        && matches!(s(&v["mode"]), "both" | "fallback")
        && v["mode"] == v["selected"]
        && v["smart"] == true
        && (v["visible"] == true || v["background"] == true)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn successful_fallback_finishes_but_parallel_waits_for_both() {
        let mut q = json!({"code":30,"mode":"fallback","peer":"PITCH","phase":"background"});
        let v = outcome(&q);
        assert_eq!(v["pending"], false);
        assert_eq!(v["wait"], 0);
        assert!(s(&v["note"]).contains("blocked in background (30)"));
        q["mode"] = json!("both");
        assert_eq!(outcome(&q)["wait"], -1);
        q["mode"] = json!("fallback");
        q["peer"] = json!("UNSURE");
        assert_eq!(outcome(&q)["wait"], -1);
        q["serverFailed"] = json!(true);
        q["http"] = json!(503);
        assert_eq!(outcome(&q)["wait"], 60000);
        assert!(s(&outcome(&q)["note"]).contains("Server HTTP 503"));
    }
    #[test]
    fn changing_the_destination_or_settings_cancels_old_authorization() {
        let q = json!({"mode":"fallback","selected":"fallback","smart":true,"background":true,"binding":"initial","current":"initial"});
        assert!(permission(&q));
        for (key, value) in [
            ("current", json!("new")),
            ("selected", json!("both")),
            ("background", json!(false)),
            ("smart", json!(false)),
            ("binding", json!("")),
        ] {
            let mut changed = q.clone();
            changed[key] = value;
            assert!(!permission(&changed));
        }
    }
}
