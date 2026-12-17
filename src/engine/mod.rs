//! The automation engine: events, channels, matching, templates, flows, guards,
//! proposals, knowledge and insight. Pure logic; the store drives it through host effects.
pub mod event;
pub mod flow;
pub mod guard;
pub mod insight;
pub mod kb;
pub mod matcher;
pub mod proposer;
pub mod segments;
pub mod template;
#[cfg_attr(not(any(test, target_os = "android")), allow(dead_code))]
pub mod store;
#[cfg(test)]
mod store_tests;

use serde_json::{json, Value as V};

/// Pure engine operations shared by the app, MCP, ACP and A2A. No phone access.
pub fn ops(v: &V) -> Option<Result<V, String>> {
    let s = |x: &V| x.as_str().unwrap_or("").to_string();
    Some(match v["op"].as_str()? {
        "flow_validate" => Ok(json!({"errors": flow::validate(&v["flow"])})),
        "flow_builtin" => Ok(flow::builtin()),
        "flow_simulate" => {
            let errs = flow::validate(&v["flow"]);
            if !errs.is_empty() {
                return Some(Err(errs.join("\n")));
            }
            let ev = event::Event::from_json(&v["event"]);
            let f = flow::Facts {
                now: v["now"].as_i64().unwrap_or(ev.stamp),
                zone: v["zone"].as_i64().unwrap_or(0),
                seed: v["seed"].as_u64().unwrap_or(1),
                dry: true,
                state: if v["state"].is_object() { v["state"].clone() } else { json!({}) },
                settings: v["settings"].clone(),
                kb: v["kb"].as_array().cloned().unwrap_or_default(),
                history: v["history"].as_array().cloned().unwrap_or_default(),
                lists: v["lists"].clone(),
                ..Default::default()
            };
            let o = flow::run(&v["flow"], &ev, &f, v["resume"].as_str());
            Ok(json!({"status":o.status,"reason":o.reason,"steps":o.steps,"effects":o.effects,"timers":o.timers,"state":o.state,"replied":o.replied}))
        }
        "template_render" => template::render(&s(&v["template"]), &v["scope"], v["seed"].as_u64().unwrap_or(1)).map(V::from),
        "segments" => Ok(segments::count(&s(&v["text"]))),
        "match_test" => matcher::Matcher::parse(&v["match"]).map(|m| json!({"hit": m.test(&s(&v["text"]))})),
        "kb_search" => Ok(json!(kb::search(&v["entries"].as_array().cloned().unwrap_or_default(), &s(&v["query"]), 3))),
        "proposal_validate" => match proposer::ProposalKind::parse(&s(&v["kind"])) {
            Some(k) => proposer::validate(k, &s(&v["answer"])),
            None => Err("Unknown proposal kind".into()),
        },
        "providers" => Ok(proposer::providers(&v["connection"], v["local"] == true)),
        "insight" => Ok(json!({"sentiment": insight::sentiment(&s(&v["text"])), "intent": insight::intent(&s(&v["text"]), if v["intents"].is_object() { &v["intents"] } else { &V::Null }).or_else(|| insight::intent(&s(&v["text"]), &insight::default_intents())).map(|x| json!({"name":x.0,"score":x.1}))})),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ops_are_the_same_for_app_mcp_acp_and_a2a() {
        let flow = json!({"name":"Hi","nodes":[{"id":"m","type":"Match","match":{"mode":"contains","pattern":"hello"},"next":"r"},{"id":"r","type":"Reply","texts":["Hi {first_name}"]}]});
        let req = json!({"op":"flow_simulate","flow":flow,"event":{"source":"SMS","sender":"+1","name":"Ann Lee","text":"hello there"}});
        let direct = crate::run(&req).unwrap();
        assert_eq!(direct["effects"][0][3], "Hi Ann");
        let mut peer = crate::protocol::Peer::default();
        let mcp = peer.handle(&json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"automation","arguments":req}})).unwrap();
        let text = mcp["result"]["content"][0]["text"].as_str().unwrap();
        assert_eq!(serde_json::from_str::<V>(text).unwrap(), direct);
        let a2a = peer.handle(&json!({"jsonrpc":"2.0","id":2,"method":"message/send","params":{"message":{"parts":[{"kind":"data","data":req}]}}})).unwrap();
        assert_eq!(a2a["result"]["parts"][0]["data"]["result"], direct);
        let list = peer.handle(&json!({"jsonrpc":"2.0","id":3,"method":"tools/list"})).unwrap();
        assert!(list.to_string().contains("\"automation\""));
        assert_eq!(crate::run(&json!({"op":"segments","text":"hi"})).unwrap()["segments"], 1);
        assert!(crate::run(&json!({"op":"flow_simulate","flow":{"nodes":[{"id":"a","type":"Nope"}]}})).is_err());
    }
    #[test]
    fn the_builtin_flow_is_the_existing_pipeline_and_adds_nothing() {
        // Differential parity: with only the built-in flow, the engine emits no effects,
        // so classify and delivery behave exactly as before.
        let ev = event::Event::from_json(&json!({"source":"SMS","sender":"+1","text":"order 5"}));
        let o = flow::run(&flow::builtin(), &ev, &flow::Facts::default(), None);
        assert!(o.effects.is_empty() && o.timers.is_empty() && !o.replied);
        // A1: the event key matches the conversation key the thread list uses.
        let group = event::Event::from_json(&json!({"source":"MMS","sender":"+1","thread":9,"members":["+1","+2"],"text":"x"}));
        assert_eq!(group.key(), "group:9");
        assert_eq!(ev.key(), "+1");
    }
}
