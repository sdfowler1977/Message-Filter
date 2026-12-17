//! AI setup assistant: the user describes what they want in plain words, the configured model turns it
//! into actions from a fixed list, and the user previews, applies and can undo them.
//! The model never writes settings itself; every action is checked against SETTINGS.
use super::*;

/// Every setting the assistant may change: (key, title, where it lives, kind, default).
/// kind "pref" is an app switch, "filter" a filter option, "limit" the AI reply limit.
const SETTINGS: &[(&str, &str, &str, &str, bool)] = &[
    ("attack", "Under attack", "Filter › Junk handling", "pref", false),
    ("archive", "Auto-archive new junk", "Filter › Junk handling", "pref", false),
    ("localJunk", "Keep new junk only in Spam Denied", "Filter › Junk handling", "pref", true),
    ("strictArea", "Block unknown North American areas", "Filter › Calls", "pref", false),
    ("areas", "Use area rules for SMS and MMS", "Filter › Area codes", "filter", true),
    ("privacyScreen", "Block screenshots and screen recording", "Message › Privacy", "pref", false),
    ("group", "Group messages into conversations", "Message", "pref", true),
    ("alert0", "Alerts for General", "Message › Notifications", "pref", true),
    ("alert1", "Alerts for Promotion", "Message › Notifications", "pref", false),
    ("alert2", "Alerts for Notification", "Message › Notifications", "pref", true),
    ("alert3", "Alerts for Transaction", "Message › Notifications", "pref", true),
    ("alert4", "Alerts for Junk", "Message › Notifications", "pref", false),
    ("mute", "Dismiss suspected junk alerts", "Message › Notifications", "pref", false),
    ("hub", "Include chat app notifications", "Message › Notifications", "pref", false),
    ("auto", "Explain message when opened", "AI", "pref", false),
    ("manualOverride", "Pause AI in a conversation after I reply manually", "AI › AI responses", "pref", false),
    ("aiSensitive", "Optional rule: skip codes, bank and payment texts", "AI › AI responses", "pref", false),
    ("aiMask", "Optional: hide numbers, links and emails from AI models on other computers", "AI › AI responses", "pref", false),
    ("aiInstructions", "Instructions for every AI reply (plain words; empty text clears them)", "AI › AI responses", "text", false),
    ("threadInstructions", "Instructions for this conversation (replaces the global ones; empty text resets)", "Conversation settings › AI", "thread", false),
    ("aiCat0", "AI may answer General", "AI › Category handling", "pref", true),
    ("aiCat1", "AI may answer Promotion", "AI › Category handling", "pref", false),
    ("aiCat2", "AI may answer Notification", "AI › Category handling", "pref", false),
    ("aiCat3", "AI may answer Transaction", "AI › Category handling", "pref", false),
    ("aiCat4", "AI may answer Junk", "AI › Category handling", "pref", false),
    ("aiMaxReplies", "AI replies in a row (1, 3, 5, 10 or 0 for unlimited)", "AI › AI responses", "limit", false),
];
const AREA_MODES: [(&str, i64, &str); 3] = [("allow", 0, "Allow"), ("sales", 1, "Sales risk"), ("block", 4, "Block")];

fn yes_no(b: bool) -> &'static str {
    if b { "On" } else { "Off" }
}

impl Ui<'_> {
    fn current(&mut self, key: &str) -> V {
        let Some(&(_, _, _, kind, def)) = SETTINGS.iter().find(|x| x.0 == key) else { return V::Null };
        match kind {
            "text" => json!(s(&self.p[key])),
            "thread" => {
                let t = s(&self.nav["thread"]).to_owned();
                let r = self.query("SELECT value FROM thread_settings WHERE phone=? AND key='instructions'", json!([t])).unwrap_or(json!([]));
                json!(s(&r[0][0]))
            }
            "filter" => json!(self.p["filters"][key].as_bool().unwrap_or(def)),
            "limit" => json!(self.p[key].as_i64().unwrap_or(3)),
            _ => json!(self.p[key].as_bool().unwrap_or(def)),
        }
    }
    fn area_now(&mut self, code: &str) -> Result<V> {
        let r = self.query("SELECT category,id FROM rules WHERE kind='Area' AND value=?", json!([code]))?;
        Ok(r.get(0).cloned().unwrap_or(V::Null))
    }
    /// Checks one model action and returns it in canonical form, or why it was refused.
    fn check_action(&mut self, a: &V) -> std::result::Result<V, String> {
        // C13: the assistant may write a whole automation; it is validated like any other.
        if a["flow"].is_object() {
            let mut f = a["flow"].clone();
            if s(&f["name"]).trim().is_empty() {
                return Err("The automation needs a name".into());
            }
            let errs = crate::engine::flow::validate(&f);
            if !errs.is_empty() {
                return Err(format!("The automation is not valid: {}", errs.join("; ")));
            }
            if !f["enabled"].is_boolean() {
                f["enabled"] = json!(false);
            }
            if !f["dry"].is_boolean() {
                f["dry"] = json!(f["enabled"] != true);
            }
            return Ok(json!({"flow":f}));
        }
        if a["flowUndo"].is_string() {
            return Ok(a.clone());
        }
        if let Some(code) = a["area"].as_str() {
            let code = code.trim().trim_start_matches('+').trim_start_matches('1');
            if code.len() != 3 || !code.chars().all(|c| c.is_ascii_digit()) {
                return Err(format!("{code} is not a 3-digit area code"));
            }
            let mode = s(&a["mode"]).to_lowercase();
            let given = a["category"].as_i64();
            let Some(&(_, cat, _)) = AREA_MODES.iter().find(|m| m.0 == mode || Some(m.1) == given) else {
                return Err(format!("Area mode {mode} is not allow, sales or block"));
            };
            run(&json!({"op":"validate","rule":["Area", code, cat]})).map_err(|e| e.to_string())?;
            return Ok(json!({"area":code,"category":cat}));
        }
        let key = s(&a["key"]);
        let Some(&(_, _, _, kind, _)) = SETTINGS.iter().find(|x| x.0 == key) else {
            return Err(format!("{key} is not a setting the assistant can change"));
        };
        match kind {
            "thread" if s(&self.nav["thread"]).is_empty() => Err("Open a conversation to give it its own instructions".into()),
            "text" | "thread" => match a["value"].as_str() {
                Some(t) if t.chars().count() <= 2000 => Ok(json!({"key":key,"value":t.trim()})),
                Some(_) => Err("Instructions must be under 2,000 characters".into()),
                None => Err("Instructions must be text".into()),
            },
            "limit" => match a["value"].as_i64() {
                Some(n @ (0 | 1 | 3 | 5 | 10)) => Ok(json!({"key":key,"value":n})),
                _ => Err("AI replies in a row must be 1, 3, 5, 10 or unlimited".into()),
            },
            _ => match a["value"].as_bool() {
                Some(b) => Ok(json!({"key":key,"value":b})),
                None => Err(format!("{key} must be on or off")),
            },
        }
    }
    fn describe(&mut self, a: &V) -> Result<String> {
        if a["flow"].is_object() {
            let f = &a["flow"];
            let existing = self.query("SELECT body FROM flows WHERE lower(name)=lower(?)", json!([s(&f["name"])]))?;
            let steps = |v: &V| items(&v["nodes"]).iter().map(|n| format!("{} {}", s(&n["type"]), s(&n["id"]))).collect::<Vec<_>>();
            let now = steps(f);
            let state = format!("{}{}", if f["enabled"] == true { "on" } else { "off" }, if f["dry"] == true { ", dry run" } else { "" });
            return Ok(match existing.get(0) {
                Some(r) => {
                    let before = steps(&serde_json::from_str(s(&r[0])).unwrap_or(V::Null));
                    let added: Vec<_> = now.iter().filter(|x| !before.contains(x)).cloned().collect();
                    let removed: Vec<_> = before.iter().filter(|x| !now.contains(x)).cloned().collect();
                    format!("Automation {}: change ({state}){}{}
Automations", s(&f["name"]), if added.is_empty() { String::new() } else { format!(" + {}", added.join(", ")) }, if removed.is_empty() { String::new() } else { format!(" − {}", removed.join(", ")) })
                }
                None => format!("New automation {} ({state}): {}
Automations", s(&f["name"]), now.join(" → ")),
            });
        }
        if a["flowUndo"].is_string() {
            return Ok(format!("Undo automation {}", s(&a["flowUndo"])));
        }
        if let Some(code) = a["area"].as_str() {
            let now = self.area_now(code)?;
            let name = |c: i64| AREA_MODES.iter().find(|m| m.1 == c).map(|m| m.2).unwrap_or("Allow");
            let before = if now.is_null() { "not listed".to_owned() } else { name(num(&now[0])).to_owned() };
            return Ok(format!("Area code {code}: {before} → {} (contacts and people you've texted are exempt)\nFilter › Area codes", name(num(&a["category"]))));
        }
        let key = s(&a["key"]);
        let (_, title, place, kind, _) = *SETTINGS.iter().find(|x| x.0 == key).unwrap();
        let show = |v: &V| match kind {
            "limit" => menu::limit_text(v.as_i64().unwrap_or(3)),
            "text" | "thread" if s(v).is_empty() => "none".to_owned(),
            "text" | "thread" => format!("“{}”", s(v)),
            _ => yes_no(flag(v)).to_owned(),
        };
        Ok(format!("{}: {} → {}\n{place}", title.split(" (").next().unwrap_or(title), show(&self.current(key)), show(&a["value"])))
    }
    fn apply_action(&mut self, a: &V) -> Result<V> {
        if a["flow"].is_object() || a["flowUndo"].is_string() {
            let target = if a["flow"].is_object() { a["flow"].clone() } else { a["previous"].clone() };
            let name = if a["flow"].is_object() { s(&a["flow"]["name"]).to_string() } else { s(&a["flowUndo"]).to_string() };
            let flows = self.automation_list()?;
            let before = flows.into_iter().find(|f| s(&f["name"]).eq_ignore_ascii_case(&name));
            let undo = json!({"flowUndo":name,"previous":before.clone().unwrap_or(V::Null)});
            if let Some(b) = &before {
                self.exec("DELETE FROM flows WHERE id=?", json!([b["id"]]))?;
            }
            if target.is_object() {
                let mut t = target;
                if let Some(b) = &before {
                    t["id"] = b["id"].clone();
                }
                self.automation_save(&t)?;
            }
            return Ok(undo);
        }
        if let Some(code) = a["area"].as_str() {
            let now = self.area_now(code)?;
            let id = if now.is_null() { -1 } else { num(&now[1]) };
            self.call(json!(["saveRule", ["Area", code, a["category"]], id]))?;
            return Ok(if now.is_null() { json!({"area":code,"remove":true}) } else { json!({"area":code,"category":now[0]}) });
        }
        let key = s(&a["key"]);
        let old = json!({"key":key,"value":self.current(key)});
        if key == "threadInstructions" {
            let t = s(&self.nav["thread"]).to_owned();
            if s(&a["value"]).is_empty() {
                self.exec("DELETE FROM thread_settings WHERE phone=? AND key='instructions'", json!([t]))?;
            } else {
                self.exec("INSERT OR REPLACE INTO thread_settings(phone,key,value) VALUES(?,'instructions',?)", json!([t, a["value"]]))?;
            }
        } else if SETTINGS.iter().any(|x| x.0 == key && x.3 == "filter") {
            let mut f = self.p["filters"].clone();
            f[key] = a["value"].clone();
            self.store(json!({"filters":f}))?;
            self.call(json!(["reschedule"]))?;
        } else {
            self.store(json!({(key):a["value"]}))?;
        }
        Ok(old)
    }
    /// Plain-words fallback when the configured model is unreachable: area code blocks and a few switches.
    fn understand_locally(text: &str) -> V {
        let t = text.to_lowercase();
        let mut actions = vec![];
        let words: Vec<&str> = t.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
        for (i, w) in words.iter().enumerate() {
            if w.len() == 3 && w.chars().all(|c| c.is_ascii_digit()) {
                let near = words[i.saturating_sub(3)..i].join(" ");
                let mode = if near.contains("allow") { "allow" } else if near.contains("block") { "block" } else { continue };
                actions.push(json!({"area":w,"mode":mode}));
            }
        }
        if let Some(f) = Self::flow_from_words(text) {
            actions.push(json!({"flow":f}));
        }
        if t.contains("screenshot") {
            actions.push(json!({"key":"privacyScreen","value":t.contains("block") || t.contains("no screenshot")}));
        }
        json!({"actions":actions,"unmapped":[],"summary":""})
    }
    fn setup_prompt(&mut self, text: &str, section: &str) -> String {
        let in_thread = !s(&self.nav["thread"]).is_empty();
        let mut list = vec![];
        for (k, t, w, kind, _) in SETTINGS {
            if *kind == "thread" && !in_thread {
                continue;
            }
            let now = self.current(k);
            let kind = match *kind { "limit" => "number", "text" | "thread" => "text", _ => "on/off" };
            list.push(format!("{k} | {t} | {w} | {kind} | now {now}"));
        }
        format!(
            "You configure the Spam Denied SMS app. Turn the user's request into setting actions.\n\
Allowed actions only:\n- {{\"key\":\"<key>\",\"value\":true|false}} for on/off settings, a number for aiMaxReplies, or the full new text for instructions (write the user's rule as an instruction to the AI, and keep any existing instructions they did not ask to change)\n\
- {{\"area\":\"<3-digit area code>\",\"mode\":\"block\"|\"sales\"|\"allow\"}} for area code rules (contacts and existing conversations are always exempt)\n\
- {{\"flow\":{{\"name\":\"...\",\"enabled\":false,\"nodes\":[...]}}}} to create or replace an automation by name. Node types: Match (match:{{mode:any|exact|contains|starts|ends|wildcard|regex|similar,pattern}}), Reply (texts:[...]), Window (start,end HH:MM, days 1-7), Cooldown (seconds), Delay (seconds), WaitReply (timeout, else), Menu (prompt, options:[{{key,label,next}}]), Faq, Proposal (instructions), Handoff (text), End. Each node has id and next. New automations stay off unless the user asked to turn them on.\n\
Settings (key | title | where | type | current):\n{}\n\
AI replies are turned on per conversation from that conversation's menu; there is no global auto-reply switch.\n\
Reply with JSON only: {{\"actions\":[...],\"unmapped\":[\"part of the request you cannot do with these actions\"],\"summary\":\"one short sentence\"}}\n\
The user is in the {} settings.\nRequest: {}",
            list.join("\n"),
            if section.is_empty() { "top-level" } else { section },
            text
        )
    }
    pub(super) fn setup_assistant(&mut self, a: &V) -> Result {
        match s(&a[0]) {
            "assistantSetup" => {
                let section = s(&a[1]).to_owned();
                self.out.push(json!([
                    "popup",
                    "AI setup assistant",
                    [
                        note("Describe what you want in your own words. You'll see exactly what changes before anything is applied, and you can undo it."),
                        field("want", "e.g. block all 702 numbers except contacts", "", "text"),
                        primary("Preview changes", json!(["assistantPlan", section])),
                        output(),
                        if items(&self.p["setupUndo"]).is_empty() { json!(["slot", "undo"]) } else { button("Undo the last assistant changes", json!(["assistantUndo"])) },
                    ],
                    "dialog"
                ]));
            }
            "assistantPlan" => {
                let want = s(&self.fields["want"]).trim().to_owned();
                required(&want, "Describe what you want to set up")?;
                self.result(vec![note("Working it out with the configured model…")]);
                self.out.push(task(json!(["assistantRun", a[1], want])));
            }
            "assistantRun" => {
                let section = s(&a[1]).to_owned();
                let want = s(&a[2]).to_owned();
                let prompt = self.setup_prompt(&want, &section);
                let reply = self.call(json!(["setupModel", prompt])).ok();
                let text = reply.as_ref().and_then(|r| r.as_str()).unwrap_or("").to_owned();
                let parsed = text
                    .find('{')
                    .zip(text.rfind('}'))
                    .and_then(|(i, j)| serde_json::from_str::<V>(&text[i..=j]).ok());
                let (plan, source) = match parsed {
                    Some(p) => (p, "the configured model"),
                    None => (Self::understand_locally(&want), "offline (model unavailable)"),
                };
                let mut ok = vec![];
                let mut n = vec![];
                if !s(&plan["summary"]).is_empty() {
                    n.push(note(s(&plan["summary"])));
                }
                for act in items(&plan["actions"]) {
                    match self.check_action(act) {
                        Ok(v) if v["key"].is_string() && self.current(s(&v["key"])) == v["value"] => {
                            n.push(note(format!("Already set: {}", self.describe(&v)?.lines().next().unwrap_or("").split(':').next().unwrap_or(""))));
                        }
                        Ok(v) => {
                            n.push(label(self.describe(&v)?, 15, "ink"));
                            ok.push(v);
                        }
                        Err(why) => n.push(accent(format!("Skipped: {why}"))),
                    }
                }
                let mut missing: Vec<String> = items(&plan["unmapped"]).iter().map(|x| s(x).to_owned()).filter(|x| !x.is_empty()).collect();
                if ok.is_empty() && missing.is_empty() {
                    missing.push(want.clone());
                }
                for m in &missing {
                    let hits = menu::find_settings(m, "");
                    n.push(accent(format!("I can't set \u{201c}{m}\u{201d} automatically.")));
                    if hits.is_empty() {
                        n.push(note("Open the menu and use settings search to find it."));
                    } else {
                        n.push(note(format!("Look in: {}", hits.join(" · "))));
                    }
                }
                n.push(note(format!("Planned by {source}")));
                if !ok.is_empty() {
                    let count = ok.len();
                    n.push(primary(format!("Apply {count} change{}", if count == 1 { "" } else { "s" }), json!(["assistantApply", ok])));
                }
                self.result(n);
            }
            "assistantApply" => {
                let mut undo = vec![];
                let mut checked = vec![];
                for act in items(&a[1]) {
                    checked.push(self.check_action(act).map_err(|e| e.to_string())?);
                }
                for act in &checked {
                    undo.push(self.apply_action(act)?);
                }
                self.store(json!({"setupUndo":undo}))?;
                self.result(vec![
                    accent(format!("Applied {} change{}", checked.len(), if checked.len() == 1 { "" } else { "s" })),
                    button("Undo", json!(["assistantUndo"])),
                ]);
                self.refresh();
            }
            "assistantUndo" => {
                let undo = self.p["setupUndo"].clone();
                if items(&undo).is_empty() {
                    return Err("Nothing to undo".into());
                }
                for act in items(&undo).iter().rev() {
                    if act["remove"] == true {
                        self.exec("DELETE FROM rules WHERE kind='Area' AND value=?", json!([act["area"]]))?;
                        self.call(json!(["reschedule"]))?;
                    } else {
                        let v = self.check_action(act).map_err(|e| e.to_string())?;
                        self.apply_action(&v)?;
                    }
                }
                self.store(json!({"setupUndo":[]}))?;
                self.result(vec![accent("Undone. Your settings are back the way they were.")]);
                self.refresh();
            }
            _ => return Err("Unknown setup action".into()),
        }
        Ok(())
    }
}

impl Ui<'_> {
    fn automation_list(&mut self) -> Result<Vec<V>> {
        let prefs = self.engine_prefs();
        let now = self.p["now"].as_i64().unwrap_or(0);
        let mut rt = crate::engine::store::Rt { host: &mut *self.host, prefs, now, zone: 0, seed: 1 };
        rt.flows()
    }
    fn automation_save(&mut self, f: &V) -> Result<String> {
        let prefs = self.engine_prefs();
        let now = self.p["now"].as_i64().unwrap_or(0);
        let mut rt = crate::engine::store::Rt { host: &mut *self.host, prefs, now, zone: 0, seed: 1 };
        rt.save_flow(f)
    }
    /// Plain words such as: when someone texts "hours", reply "We open at 9".
    fn flow_from_words(text: &str) -> Option<V> {
        let re = crate::engine::matcher::compile(r#"(?:when|if)\s+(?:someone|anyone|they|people|a person)?\s*(?:texts?|says?|sends?|asks?(?:\s+about)?|writes?)\s+["“]?([^"”,]+?)["”]?\s*,?\s*(?:then\s+)?(?:reply|respond|answer|say|text back)(?:\s+with)?\s+["“]?(.+?)["”]?\s*$"#).ok()?;
        let c = re.captures(text.trim())?;
        let (word, reply) = (c[1].trim().to_string(), c[2].trim().to_string());
        if word.is_empty() || reply.is_empty() {
            return None;
        }
        Some(json!({"name":format!("Reply to {word}"),"enabled":false,"dry":true,"nodes":[
            {"id":"match","type":"Match","match":{"mode":"contains","pattern":word},"next":"reply"},
            {"id":"reply","type":"Reply","texts":[reply]}]}))
    }
}
