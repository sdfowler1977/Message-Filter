//! A5: the flow graph IR, save-time validation and a deterministic evaluator.
//! The evaluator is pure: the store gathers facts, the evaluator returns effects,
//! journal steps, timers and the new conversation state.
use super::event::Event;
use super::matcher::Matcher;
use super::template::{self, clock, Rng};
use super::{guard, kb, segments};
use serde_json::{json, Value as V};
use std::collections::{HashMap, HashSet};

pub const MAX_STEPS: usize = 64;
pub const TYPES: [&str; 27] = [
    "Match", "If", "Switch", "Audience", "Window", "Cooldown", "Repeat", "Probability", "Budget", "Category", "FirstMessage",
    "Debounce", "Delay", "WaitReply", "Reply", "Menu", "Faq", "Proposal", "Tag", "Assignment", "Handoff", "HttpRequest",
    "Output", "Cancellation", "Goto", "End", "Builtin",
];
const WAITS: [&str; 4] = ["Delay", "WaitReply", "Menu", "Debounce"];

fn s(v: &V) -> &str {
    v.as_str().unwrap_or("")
}
fn list(v: &V) -> Vec<V> {
    v.as_array().cloned().unwrap_or_default()
}

/// The existing receive → classify → quarantine/deliver → per-thread AI pipeline, shown as
/// the always-on built-in flow. Its decisions come from the same code as before.
pub fn builtin() -> V {
    json!({"id":"builtin.filter","name":"Built-in filter","builtin":true,"enabled":true,"priority":1000,
        "trigger":{"channels":["sms","mms","chat"]},
        "nodes":[{"id":"classify","type":"Builtin","title":"Classify, quarantine or deliver, then per-conversation AI"}]})
}

fn edges(n: &V) -> Vec<String> {
    let mut e = vec![];
    for k in ["next", "else", "timeout", "error", "target", "outside"] {
        if let Some(x) = n[k].as_str() {
            e.push(x.to_string());
        }
    }
    for k in ["options", "cases"] {
        for o in list(&n[k]) {
            if let Some(x) = o["next"].as_str() {
                e.push(x.to_string());
            }
        }
    }
    e.into_iter().filter(|x| !x.is_empty() && x != "end").collect()
}

pub fn start(flow: &V) -> String {
    flow["start"].as_str().map(String::from).unwrap_or_else(|| s(&flow["nodes"][0]["id"]).to_string())
}

/// Explained save-time errors. An empty list means the flow can run.
pub fn validate(flow: &V) -> Vec<String> {
    let mut errs = vec![];
    if flow["builtin"] == true {
        return errs;
    }
    if s(&flow["name"]).trim().is_empty() {
        errs.push("Give the flow a name".into());
    }
    let nodes = list(&flow["nodes"]);
    if nodes.is_empty() || nodes.len() > 100 {
        errs.push("A flow needs 1 to 100 steps".into());
        return errs;
    }
    let mut ids = HashSet::new();
    let mut by: HashMap<String, V> = HashMap::new();
    for n in &nodes {
        let id = s(&n["id"]).to_string();
        if id.is_empty() || id == "end" || !ids.insert(id.clone()) {
            errs.push(format!("Step id '{id}' is missing or used twice"));
        }
        by.insert(id, n.clone());
    }
    let sample = json!({"event":{"text":"sample","sender":"+15555550100","name":"Sample","channel":"sms"},"now":0,"zone":0,"capture":["sample"],"thread":{"slots":{},"tags":{}},"lists":{},"constants":{}});
    for n in &nodes {
        let id = s(&n["id"]);
        let t = s(&n["type"]);
        if !TYPES.contains(&t) {
            errs.push(format!("{id}: unknown step type '{t}'"));
            continue;
        }
        if t == "Builtin" {
            errs.push(format!("{id}: the built-in filter step cannot be added to a user flow"));
        }
        for e in edges(n) {
            if !by.contains_key(&e) {
                errs.push(format!("{id}: goes to '{e}', which is not a step"));
            }
        }
        let tmpl = |x: &V, errs: &mut Vec<String>| {
            if let Err(e) = template::render(s(x), &sample, 1) {
                if !e.contains("Unknown variable {thread") {
                    errs.push(format!("{id}: {e}"));
                }
            }
        };
        match t {
            "Match" => {
                if let Err(e) = Matcher::parse(&n["match"]) {
                    errs.push(format!("{id}: {e}"));
                }
            }
            "If" => {
                if let Err(e) = template::condition(s(&n["expr"]), &sample, 1) {
                    if !e.contains("Unknown variable {thread") {
                        errs.push(format!("{id}: {e}"));
                    }
                }
            }
            "Switch" => {
                for c in list(&n["cases"]) {
                    if let Err(e) = Matcher::parse(&c["match"]) {
                        errs.push(format!("{id}: {e}"));
                    }
                }
            }
            "Reply" => {
                let texts = list(&n["texts"]);
                if texts.is_empty() || texts.iter().any(|x| s(x).trim().is_empty()) {
                    errs.push(format!("{id}: add at least one reply text"));
                }
                for x in &texts {
                    tmpl(x, &mut errs);
                }
            }
            "Menu" => {
                if list(&n["options"]).is_empty() {
                    errs.push(format!("{id}: a menu needs options"));
                }
                tmpl(&n["prompt"], &mut errs);
            }
            "Delay" | "Debounce" => {
                if n["seconds"].as_f64().unwrap_or(-1.0) < 0.0 && n["min"].as_f64().is_none() {
                    errs.push(format!("{id}: set how long to wait"));
                }
            }
            "Probability" => {
                let p = n["p"].as_f64().unwrap_or(-1.0);
                if !(0.0..=1.0).contains(&p) {
                    errs.push(format!("{id}: probability must be 0 to 1"));
                }
            }
            "HttpRequest" => {
                if let Err(e) = guard::private_url(s(&n["url"])) {
                    errs.push(format!("{id}: {e}"));
                }
            }
            "Goto" => {
                if n["target"].as_str().unwrap_or("").is_empty() {
                    errs.push(format!("{id}: choose the step to go to"));
                }
            }
            _ => {}
        }
    }
    // Reachability from the start step.
    let first = start(flow);
    if !by.contains_key(&first) {
        errs.push(format!("Start step '{first}' does not exist"));
        return errs;
    }
    let mut seen = HashSet::new();
    let mut stack = vec![first.clone()];
    while let Some(x) = stack.pop() {
        if seen.insert(x.clone()) {
            if let Some(n) = by.get(&x) {
                stack.extend(edges(n));
            }
        }
    }
    for n in &nodes {
        if !seen.contains(s(&n["id"])) {
            errs.push(format!("{}: can never be reached", s(&n["id"])));
        }
    }
    // A loop must pass through a wait (menu, reply wait or delay), so it can never spin.
    fn dfs(x: &str, by: &HashMap<String, V>, path: &mut Vec<String>, done: &mut HashSet<String>, errs: &mut Vec<String>) {
        if let Some(i) = path.iter().position(|p| p == x) {
            let cycle = &path[i..];
            if !cycle.iter().any(|c| WAITS.contains(&s(&by[c]["type"]))) {
                errs.push(format!("Loop {} has no wait step, so it could repeat forever", cycle.join(" → ")));
            }
            return;
        }
        if !done.insert(x.to_string()) {
            return;
        }
        path.push(x.to_string());
        if let Some(n) = by.get(x) {
            for e in edges(n) {
                dfs(&e, by, path, done, errs);
            }
        }
        path.pop();
        done.remove(x);
        done.insert(format!("#{x}"));
    }
    let mut done = HashSet::new();
    dfs(&first, &by, &mut vec![], &mut done, &mut errs);
    errs.dedup();
    errs
}

/// What the store knows about this flow, contact and thread when the event arrives.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub now: i64,
    pub zone: i64,
    pub seed: u64,
    pub dry: bool,
    pub last_fire: Option<i64>,
    pub last_text: Option<(String, i64)>,
    pub contact_hour: i64,
    pub global_hour: i64,
    pub earlier_inbound: i64,
    pub turn: i64,
    pub ai_auto: bool,
    pub settings: V,
    pub state: V,
    pub kb: Vec<V>,
    pub history: Vec<V>,
    pub lists: V,
}

#[derive(Debug, Default)]
pub struct Outcome {
    pub effects: Vec<V>,
    pub steps: Vec<V>,
    pub timers: Vec<V>,
    pub state: V,
    pub replied: bool,
    pub status: String,
    pub reason: String,
}

fn find<'a>(flow: &'a V, id: &str) -> Option<&'a V> {
    flow["nodes"].as_array()?.iter().find(|n| n["id"] == id)
}

fn scope(ev: &Event, f: &Facts, capture: &[String], state: &V) -> V {
    json!({"event": ev.to_json(), "now": f.now, "zone": f.zone, "capture": capture,
        "thread": {"slots": state["values"], "tags": state["tags"], "summary": state["summary"]},
        "lists": f.lists, "constants": f.settings["constants"], "previous": f.history.last().map(|h| h[1].clone()).unwrap_or(V::Null),
        "replyCount": f.turn, "dryRun": f.dry})
}

/// Runs one flow for one event, from its start or from a resume point.
pub fn run(flow: &V, ev: &Event, f: &Facts, resume: Option<&str>) -> Outcome {
    let mut out = Outcome { state: if f.state.is_object() { f.state.clone() } else { json!({}) }, ..Default::default() };
    for k in ["values", "tags"] {
        if !out.state[k].is_object() {
            out.state[k] = json!({});
        }
    }
    let mut rng = Rng(f.seed.wrapping_mul(2654435761).wrapping_add(ev.id as u64) | 1);
    let mut capture: Vec<String> = vec![ev.text.clone()];
    let key = ev.key();
    let flow_id = s(&flow["id"]).to_string();
    let mut cur = resume.map(String::from).unwrap_or_else(|| start(flow));
    // A conversation parked in this flow's menu or reply wait continues there.
    if resume.is_none() && out.state["flow"] == flow_id.as_str() {
        if let Some(n) = out.state["node"].as_str().and_then(|id| find(flow, id)) {
            let idle = n["idle"].as_i64().or_else(|| find(flow, &start(flow)).and_then(|x| x["idle"].as_i64())).unwrap_or(0);
            let entered = out.state["entered"].as_i64().unwrap_or(0);
            if idle > 0 && f.now - entered > idle * 1000 {
                out.steps.push(json!({"node":n["id"],"type":n["type"],"decision":"reset","reason":"idle timeout, back to the start"}));
                out.state["node"] = V::Null;
            } else {
                cur = format!("@{}", s(&n["id"]));
            }
        }
    }
    let mut steps = 0;
    while !cur.is_empty() && cur != "end" {
        steps += 1;
        if steps > MAX_STEPS {
            out.status = "error".into();
            out.reason = "Stopped after 64 steps".into();
            return out;
        }
        let (waiting_here, id) = match cur.strip_prefix('@') {
            Some(x) => (true, x.to_string()),
            None => (false, cur.clone()),
        };
        let Some(n) = find(flow, &id).cloned() else {
            out.status = "error".into();
            out.reason = format!("Missing step {id}");
            return out;
        };
        let t = s(&n["type"]).to_string();
        let next = s(&n["next"]).to_string();
        let otherwise = s(&n["else"]).to_string();
        let sc = scope(ev, f, &capture, &out.state);
        let step = |decision: &str, reason: String| json!({"node":id,"type":t,"decision":decision,"reason":reason});
        let skip = |out: &mut Outcome, step: V, reason: &str, otherwise: &str| -> String {
            out.steps.push(step);
            if otherwise.is_empty() {
                out.status = "skipped".into();
                out.reason = reason.to_string();
                "end".into()
            } else {
                otherwise.to_string()
            }
        };
        cur = match t.as_str() {
            "Match" => match Matcher::parse(&n["match"]).map(|m| m.test(&ev.text)) {
                Ok(Some(c)) => {
                    capture = c;
                    out.steps.push(step("pass", format!("matched {}", s(&n["match"]["pattern"]))));
                    next
                }
                Ok(None) => { let st = step("fail", "no match".into()); skip(&mut out, st, "no match", &otherwise) }
                Err(e) => { out.status = "error".into(); out.reason = e; return out; }
            },
            "If" => match template::condition(s(&n["expr"]), &sc, rng.next()) {
                Ok(true) => { out.steps.push(step("pass", s(&n["expr"]).into())); next }
                Ok(false) => { let st = step("fail", format!("{} is false", s(&n["expr"]))); skip(&mut out, st, "condition is false", &otherwise) }
                Err(e) => { out.status = "error".into(); out.reason = e; return out; }
            },
            "Switch" => {
                let mut to = None;
                for c in list(&n["cases"]) {
                    if let Ok(Some(cap)) = Matcher::parse(&c["match"]).map(|m| m.test(&ev.text)) {
                        capture = cap;
                        to = Some(s(&c["next"]).to_string());
                        out.steps.push(step("pass", format!("case {}", s(&c["match"]["pattern"]))));
                        break;
                    }
                }
                match to {
                    Some(x) => x,
                    None => { let st = step("fail", "no case matched".into()); skip(&mut out, st, "no case matched", &otherwise) }
                }
            }
            "Audience" | "Window" | "Cooldown" | "Repeat" | "Probability" | "Budget" | "Category" | "FirstMessage" => {
                match guard::check(&t, &n, ev, f, &mut rng) {
                    Ok(why) => { out.steps.push(step("pass", why)); next }
                    Err(why) => {
                        let st = step("skip", why.clone());
                        if t == "Window" && n["outside"].as_str().map_or(false, |x| !x.is_empty()) {
                            out.steps.push(st);
                            s(&n["outside"]).to_string()
                        } else {
                            skip(&mut out, st, &why, &otherwise)
                        }
                    }
                }
            }
            "Debounce" => {
                if waiting_here {
                    next
                } else {
                    let secs = n["seconds"].as_i64().unwrap_or(8);
                    out.effects.push(json!(["cancelTimers", key, flow_id, "debounce"]));
                    out.timers.push(json!({"node":next,"due":f.now + secs * 1000,"kind":"debounce","cancelOnReply":false}));
                    out.steps.push(step("wait", format!("waiting {secs}s for the burst to settle")));
                    out.status = "waiting".into();
                    return out;
                }
            }
            "Delay" => {
                let secs = match (n["min"].as_i64(), n["max"].as_i64()) {
                    (Some(a), Some(b)) if b > a => a + rng.below((b - a + 1) as u64) as i64,
                    _ => n["seconds"].as_i64().unwrap_or(0),
                };
                let cancel = n["cancelOnReply"].as_bool().unwrap_or(flow["cancelOnReply"].as_bool().unwrap_or(true));
                out.timers.push(json!({"node":next,"due":f.now + secs * 1000,"kind":"delay","cancelOnReply":cancel}));
                out.steps.push(step("wait", format!("follow-up in {}", guard::human(secs))));
                out.status = "waiting".into();
                return out;
            }
            "WaitReply" => {
                if waiting_here {
                    out.state["node"] = V::Null;
                    out.effects.push(json!(["cancelTimers", key, flow_id, "timeout"]));
                    out.steps.push(step("pass", "reply arrived".into()));
                    next
                } else {
                    let secs = n["timeout"].as_i64().unwrap_or(3600);
                    out.state["flow"] = json!(flow_id);
                    out.state["node"] = json!(id);
                    out.state["entered"] = json!(f.now);
                    if let Some(to) = n["else"].as_str().filter(|x| !x.is_empty()) {
                        out.timers.push(json!({"node":to,"due":f.now + secs * 1000,"kind":"timeout","cancelOnReply":false}));
                    }
                    out.steps.push(step("wait", format!("waiting up to {} for a reply", guard::human(secs))));
                    out.status = "waiting".into();
                    return out;
                }
            }
            "Reply" | "Proposal" if f.ai_auto && n["evenWithAi"] != true => {
                out.steps.push(step("skip", "this conversation's own AI auto-reply is answering".into()));
                out.status = "skipped".into();
                out.reason = "the conversation's AI auto-reply is on".into();
                return out;
            }
            "Reply" => {
                let texts: Vec<String> = list(&n["texts"]).iter().map(|x| s(x).to_string()).collect();
                let picked: Vec<String> = match s(&n["mode"]) {
                    "all" => texts.clone(),
                    "ordered" | "roundrobin" => vec![texts[(f.turn.max(0) as usize) % texts.len().max(1)].clone()],
                    _ => vec![texts[rng.below(texts.len() as u64) as usize].clone()],
                };
                let mut gap = 0;
                for (i, raw) in picked.iter().enumerate() {
                    let body = match template::render(raw, &sc, rng.next()) {
                        Ok(b) => b,
                        Err(e) => { out.status = "error".into(); out.reason = format!("Reply not sent: {e}"); out.steps.push(step("error", out.reason.clone())); return out; }
                    };
                    let header = s(&f.settings["header"]);
                    let footer = s(&f.settings["footer"]);
                    let mut text = body;
                    if i == 0 && !header.is_empty() { text = format!("{header}\n{text}"); }
                    if i + 1 == picked.len() && !footer.is_empty() { text = format!("{text}\n{footer}"); }
                    match guard::guardrails(&f.settings["guard"], &text) {
                        guard::Verdict::Pass => {}
                        guard::Verdict::Redact(x) => { out.steps.push(step("redact", "guardrail redacted part of the reply".into())); text = x; }
                        guard::Verdict::Draft(why) => {
                            out.effects.push(json!(["draft", key, text]));
                            out.steps.push(step("draft", format!("held as a draft: {why}")));
                            continue;
                        }
                        guard::Verdict::Block(why) => {
                            out.steps.push(step("skip", format!("guardrail: {why}")));
                            out.status = "skipped".into();
                            out.reason = format!("guardrail: {why}");
                            return out;
                        }
                    }
                    let seg = segments::count(&text);
                    out.effects.push(json!(["reply", ev.channel.kind(), key, text, ev.subscription, ev.channel.source(), if ev.name.is_empty() { ev.sender.clone() } else { ev.name.clone() }, gap]));
                    out.steps.push(step("act", format!("reply ({} segment{})", seg["segments"], if seg["segments"] == 1 { "" } else { "s" })));
                    gap += n["gap"].as_i64().unwrap_or(2).clamp(1, 3);
                    out.replied = true;
                }
                next
            }
            "Menu" => {
                if waiting_here {
                    let input = super::matcher::fold(&ev.text);
                    let exit = super::matcher::fold(n["exit"].as_str().unwrap_or("exit"));
                    let back = super::matcher::fold(n["back"].as_str().unwrap_or("back"));
                    if input == exit {
                        out.state["node"] = V::Null;
                        out.state["stack"] = json!([]);
                        out.steps.push(step("exit", "left the menu".into()));
                        if let Some(bye) = n["exitText"].as_str().filter(|x| !x.is_empty()) {
                            out.effects.push(json!(["reply", ev.channel.kind(), key, bye, ev.subscription, ev.channel.source(), ev.sender, 0]));
                            out.replied = true;
                        }
                        "end".into()
                    } else if input == back && !list(&out.state["stack"]).is_empty() {
                        let mut st = list(&out.state["stack"]);
                        let prev = st.pop().and_then(|x| x.as_str().map(String::from)).unwrap_or_default();
                        out.state["stack"] = json!(st);
                        out.steps.push(step("back", format!("back to {prev}")));
                        prev
                    } else {
                        let opts = list(&n["options"]);
                        let hit = opts.iter().find(|o| super::matcher::fold(s(&o["key"])) == input)
                            .or_else(|| opts.iter().find(|o| super::matcher::similarity(s(&o["label"]), &input) >= 0.8));
                        match hit {
                            Some(o) => {
                                let mut st = list(&out.state["stack"]);
                                st.push(json!(id));
                                out.state["stack"] = json!(st);
                                out.state["node"] = V::Null;
                                out.steps.push(step("pass", format!("chose {}", s(&o["label"]))));
                                s(&o["next"]).to_string()
                            }
                            None => {
                                out.steps.push(step("fail", "not a menu option, asked again".into()));
                                format!("~{id}")
                            }
                        }
                    }
                } else {
                    format!("~{id}")
                }
            }
            "Faq" => {
                let hits = kb::search(&f.kb, &ev.text, 1);
                let threshold = n["threshold"].as_f64().unwrap_or(0.35);
                match hits.first() {
                    Some(h) if h["score"].as_f64().unwrap_or(0.0) >= threshold => {
                        let answer = s(&h["answer"]).to_string();
                        out.effects.push(json!(["reply", ev.channel.kind(), key, answer, ev.subscription, ev.channel.source(), ev.sender, 0]));
                        out.steps.push(step("act", format!("answered from knowledge: {} ({:.2})", s(&h["title"]), h["score"].as_f64().unwrap_or(0.0))));
                        out.replied = true;
                        next
                    }
                    _ => { let st = step("fail", "no knowledge entry is close enough".into()); skip(&mut out, st, "no knowledge entry matched", &otherwise) }
                }
            }
            "Proposal" => {
                let prompt = super::proposer::reply_prompt(ev, f, &out.state, s(&n["instructions"]));
                out.effects.push(json!(["propose", key, prompt, ev.channel.kind(), ev.subscription, ev.channel.source(), ev.sender, s(&n["next"])]));
                out.steps.push(step("act", "asked the configured model for a reply".into()));
                out.replied = true;
                next
            }
            "Tag" => {
                let tag = s(&n["tag"]).to_string();
                out.state["tags"][&tag] = json!(n["score"].as_f64().unwrap_or(1.0));
                out.steps.push(step("act", format!("tagged {tag}")));
                next
            }
            "Assignment" => {
                let k = s(&n["key"]).to_string();
                match template::render(s(&n["value"]), &sc, rng.next()) {
                    Ok(v) => { out.state["values"][&k] = json!(v); out.steps.push(step("act", format!("{k} = {v}"))); next }
                    Err(e) => { out.status = "error".into(); out.reason = e; return out; }
                }
            }
            "Handoff" => {
                out.state["handoff"] = json!("Requested");
                let hold = s(&n["text"]).to_string();
                if !hold.is_empty() {
                    out.effects.push(json!(["reply", ev.channel.kind(), key, hold, ev.subscription, ev.channel.source(), ev.sender, 0]));
                    out.replied = true;
                }
                out.effects.push(json!(["handoff", key, ev.text]));
                out.steps.push(step("act", "handed the conversation to you".into()));
                next
            }
            "HttpRequest" => {
                let body = template::render(s(&n["body"]), &sc, rng.next()).unwrap_or_default();
                out.effects.push(json!(["http", s(&n["method"]).to_uppercase(), s(&n["url"]), body]));
                out.steps.push(step("act", format!("request to {}", s(&n["url"]))));
                next
            }
            "Output" => {
                let text = template::render(s(&n["text"]), &sc, rng.next()).unwrap_or_else(|e| e);
                out.effects.push(json!(["output", flow_id, key, text]));
                out.steps.push(step("act", "logged".into()));
                next
            }
            "Cancellation" => {
                out.effects.push(json!(["cancelTimers", key, "", ""]));
                out.steps.push(step("act", "cancelled scheduled follow-ups".into()));
                next
            }
            "Goto" => { out.steps.push(step("pass", format!("go to {}", s(&n["target"])))); s(&n["target"]).to_string() }
            "End" => { out.steps.push(step("end", "".into())); "end".into() }
            _ => { out.steps.push(step("skip", "built-in step runs in the filter".into())); "end".into() }
        };
        // "~id" means: send the menu prompt and park the conversation there.
        if let Some(menu) = cur.strip_prefix('~').map(String::from) {
            let n = find(flow, &menu).cloned().unwrap_or(V::Null);
            let sc = scope(ev, f, &capture, &out.state);
            let mut prompt = template::render(s(&n["prompt"]), &sc, 1).unwrap_or_default();
            for o in list(&n["options"]) {
                prompt.push_str(&format!("\n{}) {}", s(&o["key"]), s(&o["label"])));
            }
            out.effects.push(json!(["reply", ev.channel.kind(), key, prompt.trim(), ev.subscription, ev.channel.source(), ev.sender, 0]));
            out.replied = true;
            out.state["flow"] = json!(flow_id);
            out.state["node"] = json!(menu);
            out.state["entered"] = json!(f.now);
            out.steps.push(json!({"node":menu,"type":"Menu","decision":"wait","reason":"menu sent, waiting for a choice"}));
            out.status = "waiting".into();
            return out;
        }
    }
    if out.status.is_empty() {
        out.status = "done".into();
    }
    if out.state["node"].is_null() && out.state["flow"] == flow_id.as_str() {
        out.state["flow"] = V::Null;
    }
    let _ = clock;
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ev(text: &str) -> Event {
        Event::from_json(&json!({"id":1,"source":"SMS","sender":"+17025550101","name":"Alice Smith","text":text,"stamp":0,"thread":3}))
    }
    fn facts() -> Facts {
        Facts { now: 1_797_000_000_000, zone: -300, seed: 7, ..Default::default() }
    }
    #[test]
    fn validation_explains_broken_graphs() {
        let bad = json!({"name":"x","nodes":[
            {"id":"a","type":"Match","match":{"mode":"contains","pattern":"hi"},"next":"b"},
            {"id":"b","type":"Goto","target":"a"},
            {"id":"c","type":"Reply","texts":["{nope}"]},
            {"id":"d","type":"Reply","texts":[],"next":"zz"}]});
        let e = validate(&bad).join("\n");
        assert!(e.contains("no wait step"), "{e}");
        assert!(e.contains("c: can never be reached") && e.contains("Unknown variable {nope}"), "{e}");
        assert!(e.contains("'zz', which is not a step") && e.contains("add at least one reply text"), "{e}");
        assert!(validate(&builtin()).is_empty());
        let ok = json!({"name":"Greeting","nodes":[{"id":"a","type":"Match","match":{"mode":"any"},"next":"r"},{"id":"r","type":"Reply","texts":["Hi {first_name}"]}]});
        assert!(validate(&ok).is_empty(), "{:?}", validate(&ok));
    }
    #[test]
    fn a_keyword_flow_replies_with_captures_and_skips_others() {
        let flow = json!({"id":"f","name":"Orders","nodes":[
            {"id":"m","type":"Match","match":{"mode":"regex","pattern":"order (\\d+)"},"next":"r"},
            {"id":"r","type":"Reply","texts":["Order {1} for {first_name} is on its way"]}]});
        let o = run(&flow, &ev("where is order 552"), &facts(), None);
        assert_eq!(o.effects[0][3], "Order 552 for Alice is on its way");
        assert!(o.replied && o.status == "done");
        let miss = run(&flow, &ev("hello"), &facts(), None);
        assert!(!miss.replied && miss.status == "skipped" && miss.reason == "no match");
    }
    #[test]
    fn menus_park_the_conversation_and_resume_with_back_exit_and_idle() {
        let flow = json!({"id":"menu","name":"Menu","nodes":[
            {"id":"root","type":"Menu","prompt":"Hi! Reply with a number:","idle":600,"exitText":"Bye",
             "options":[{"key":"1","label":"Hours","next":"hours"},{"key":"2","label":"Prices","next":"sub"}]},
            {"id":"hours","type":"Reply","texts":["We open at 9"]},
            {"id":"sub","type":"Menu","prompt":"Prices for:","options":[{"key":"1","label":"Pizza","next":"pz"}]},
            {"id":"pz","type":"Reply","texts":["Pizza is $12"]}]});
        let mut f = facts();
        let o = run(&flow, &ev("hello"), &f, None);
        assert!(s(&o.effects[0][3]).contains("1) Hours\n2) Prices") && o.status == "waiting");
        f.state = o.state;
        let o = run(&flow, &ev("2"), &f, None);
        assert!(s(&o.effects[0][3]).starts_with("Prices for:"));
        f.state = o.state;
        let o = run(&flow, &ev("back"), &f, None);
        assert!(s(&o.effects[0][3]).starts_with("Hi! Reply"), "{:?}", o.effects);
        f.state = o.state;
        let o = run(&flow, &ev("hours"), &f, None);
        assert_eq!(o.effects[0][3], "We open at 9", "labels match too");
        assert!(o.state["node"].is_null());
        let mut idle = facts();
        idle.state = json!({"flow":"menu","node":"sub","entered":0});
        let o = run(&flow, &ev("1"), &idle, None);
        assert!(s(&o.effects[0][3]).starts_with("Hi! Reply"), "idle timeout returns to the start");
        let mut f2 = facts();
        f2.state = json!({"flow":"menu","node":"root","entered":f2.now});
        let o = run(&flow, &ev("exit"), &f2, None);
        assert_eq!(o.effects[0][3], "Bye");
    }
    #[test]
    fn delays_schedule_timers_and_resume_at_the_next_step() {
        let flow = json!({"id":"fu","name":"Nudge","cancelOnReply":true,"nodes":[
            {"id":"r1","type":"Reply","texts":["Thanks!"],"next":"d"},
            {"id":"d","type":"Delay","seconds":3600,"next":"r2"},
            {"id":"r2","type":"Reply","texts":["Still interested?"]}]});
        let o = run(&flow, &ev("hi"), &facts(), None);
        assert_eq!(o.timers[0]["node"], "r2");
        assert_eq!(o.timers[0]["due"], facts().now + 3_600_000);
        assert_eq!(o.timers[0]["cancelOnReply"], true);
        let later = run(&flow, &ev("hi"), &facts(), Some("r2"));
        assert_eq!(later.effects[0][3], "Still interested?");
    }
}
