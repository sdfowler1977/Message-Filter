//! Behavior tests that run the Rust screens and background controller against a
//! real SQLite database built from the shipped schema. Android contacts, SMS
//! sending and scheduling are replaced by recorded stand-ins.
use super::*;
use rusqlite::{types::ValueRef, Connection};
use std::cell::RefCell;

struct Phone {
    db: Connection,
    names: V,
    calls: RefCell<Vec<V>>,
}

fn value(v: ValueRef) -> V {
    match v {
        ValueRef::Null => V::Null,
        ValueRef::Integer(i) => json!(i),
        ValueRef::Real(f) => json!(f),
        ValueRef::Text(t) => json!(String::from_utf8_lossy(t)),
        ValueRef::Blob(_) => V::Null,
    }
}

impl Phone {
    fn new() -> Phone {
        let db = Connection::open_in_memory().unwrap();
        let schema = crate::records::schema(&json!({"version":0}));
        for st in items(&schema["statements"]) {
            db.execute_batch(s(st)).unwrap();
        }
        Phone { db, names: json!({}), calls: RefCell::new(vec![]) }
    }
    fn text(&self, sender: &str, body: &str, stamp: i64, source: &str, category: i64) -> i64 {
        self.db
            .execute(
                "INSERT INTO messages(sender,body,category,stamp,source,reason,seen) VALUES(?,?,?,?,?,?,1)",
                rusqlite::params![sender, body, category, stamp, source, if source == "Sent" { "Sent to network" } else { "Local" }],
            )
            .unwrap();
        let id = self.db.last_insert_rowid();
        self.db
            .execute("INSERT INTO decisions(message_id,intent,protected) VALUES(?,'',0)", [id])
            .unwrap();
        id
    }
    fn sql(&self, sql: &str, args: &V) -> V {
        let params: Vec<String> = items(args)
            .iter()
            .map(|a| a.as_str().map(String::from).unwrap_or_else(|| a.to_string()))
            .collect();
        let mut st = self.db.prepare(sql).unwrap();
        let cols = st.column_count();
        let mut rows = st.query(rusqlite::params_from_iter(params.iter())).unwrap();
        let mut out = vec![];
        while let Some(r) = rows.next().unwrap() {
            out.push(V::Array((0..cols).map(|i| value(r.get_ref(i).unwrap())).collect()));
        }
        V::Array(out)
    }
    fn exec(&self, sql: &str, args: &V) {
        let params: Vec<String> = items(args)
            .iter()
            .map(|a| a.as_str().map(String::from).unwrap_or_else(|| a.to_string()))
            .collect();
        self.db.execute(sql, rusqlite::params_from_iter(params.iter())).unwrap();
    }
    fn background(&self, action: V, extra: V) -> V {
        self.try_background(action, extra).unwrap()
    }
    fn try_background(&self, action: V, extra: V) -> Result<V> {
        let mut req = json!({"action":action,"now":1_000_000,"jitter":0,"connection":""});
        for (k, v) in extra.as_object().into_iter().flatten() {
            req[k] = v.clone();
        }
        let mut host = |effect: V| -> Result<V> {
            self.calls.borrow_mut().push(effect.clone());
            Ok(match s(&effect[0]) {
                "query" => self.sql(s(&effect[1]), &effect[2]),
                "exec" => {
                    self.exec(s(&effect[1]), &effect[2]);
                    V::Null
                }
                "contact" => json!(false),
                _ => json!(true),
            })
        };
        delivery::work(&req, &mut host)
    }
    fn screen(&self, action: V, state: V, prefs: V, fields: V) -> std::result::Result<V, String> {
        let req = json!({"action":action,"state":state,"prefs":prefs,"fields":fields});
        let mut host = |effect: V| -> Result<V> {
            self.calls.borrow_mut().push(effect.clone());
            Ok(match s(&effect[0]) {
                "query" => self.sql(s(&effect[1]), &effect[2]),
                "exec" => {
                    self.exec(s(&effect[1]), &effect[2]);
                    V::Null
                }
                "names" => self.names.clone(),
                "contactSearch" => {
                    let q = s(&effect[1]).to_lowercase();
                    V::Array(
                        self.names
                            .as_object()
                            .into_iter()
                            .flatten()
                            .filter(|(_, n)| s(n).to_lowercase().contains(&q))
                            .map(|(k, _)| json!(k))
                            .collect(),
                    )
                }
                "agentRead" | "agentWrite" | "replyNow" => return self.try_background(effect.clone(), json!({})),
                "aiStatus" => json!(""),
                _ => json!(true),
            })
        };
        dispatch(&req, &mut host)
    }
    fn main(&self, state: V, prefs: V) -> V {
        let view = self.screen(json!(["main"]), state, prefs, json!({})).unwrap();
        view["effects"][0].clone()
    }
}

fn nodes<'a>(tree: &'a V, kind: &str, out: &mut Vec<&'a V>) {
    if tree.is_array() {
        if tree[0] == kind && items(tree).len() > 1 {
            out.push(tree);
        }
        for n in items(tree) {
            nodes(n, kind, out);
        }
    }
}
fn all<'a>(tree: &'a V, kind: &str) -> Vec<&'a V> {
    let mut out = vec![];
    nodes(tree, kind, &mut out);
    out
}
const ALICE: &str = "+17025550101";
const BOB: &str = "+17025550102";

#[test]
fn conversations_group_every_message_of_a_contact_under_their_name() {
    let mut phone = Phone::new();
    phone.names = json!({(ALICE):"Alice Smith"});
    phone.text(ALICE, "Are we still on for lunch?", 1000, "SMS", 0);
    phone.text(ALICE, "Yes, noon works", 2000, "Sent", 0);
    phone.text(ALICE, "Photo from lunch", 3000, "MMS", 0);
    phone.text(BOB, "Call me later", 2500, "SMS", 0);
    let screen = phone.main(json!({}), json!({"receive":true}));
    let cards = all(&screen, "card");
    assert_eq!(cards.len(), 2, "one row per contact");
    assert!(s(&cards[0][1]).contains("Alice Smith"), "named by contact: {}", cards[0][1]);
    assert!(s(&cards[0][1]).contains("(3)"));
    assert_eq!(cards[0][4], "Photo from lunch", "preview shows the newest message");
    assert_eq!(cards[0][7], json!(["thread", ALICE, "SMS"]));
    assert!(s(&cards[1][1]).contains(BOB), "unnamed contacts show their number");
    assert_eq!(cards[1][7], json!(["thread", BOB, "SMS"]));
}

#[test]
fn a_conversation_reads_oldest_to_newest_with_sent_messages_marked() {
    let mut phone = Phone::new();
    phone.names = json!({(ALICE):"Alice Smith"});
    phone.text(ALICE, "first", 1000, "SMS", 0);
    phone.text(ALICE, "third", 3000, "SMS", 0);
    phone.text(ALICE, "second", 2000, "Sent", 0);
    let screen = phone.main(json!({"thread":ALICE,"source":"SMS"}), json!({"receive":true}));
    assert_eq!(screen[1][1], "Alice Smith", "header shows the contact name");
    let bubbles = all(&screen, "bubble");
    let bodies: Vec<_> = bubbles.iter().map(|b| s(&b[1])).collect();
    assert_eq!(bodies, ["first", "second", "third"]);
    assert_eq!(bubbles[1][3], true, "sent message is outgoing");
    assert_eq!(bubbles[0][3], false);
    assert!(screen.to_string().contains("quickSend"), "reply box is on the conversation screen");
    assert!(screen.to_string().contains("AI: off"));
}

#[test]
fn search_lists_matching_conversations_newest_first_and_matches_contact_names() {
    let mut phone = Phone::new();
    phone.names = json!({(ALICE):"Alice Smith"});
    phone.text(BOB, "pizza tonight?", 5000, "SMS", 0);
    phone.text("+17025550103", "pizza coupon", 9000, "SMS", 0);
    phone.text("+17025550104", "old pizza place", 1000, "SMS", 0);
    phone.text(ALICE, "see you soon", 7000, "SMS", 0);
    let threads = phone.main(json!({"search":"pizza"}), json!({"receive":true}));
    let senders: Vec<_> = all(&threads, "card").iter().map(|c| c[7][1].clone()).collect();
    assert_eq!(senders, [json!("+17025550103"), json!(BOB), json!("+17025550104")]);
    let singles = phone.main(json!({"search":"pizza"}), json!({"receive":true,"group":false}));
    let stamps: Vec<_> = all(&singles, "card").iter().map(|c| num(&c[5])).collect();
    assert_eq!(stamps, [9000, 5000, 1000], "individual results are newest first");
    let by_name = phone.main(json!({"search":"alice"}), json!({"receive":true}));
    let cards = all(&by_name, "card");
    assert_eq!(cards.len(), 1);
    assert!(s(&cards[0][1]).contains("Alice Smith"));
}

#[test]
fn the_list_scrolls_continuously_instead_of_paging() {
    let phone = Phone::new();
    for i in 0..150 {
        phone.text(&format!("+1702555{:04}", i), "hello", 1000 + i, "SMS", 0);
    }
    let first = phone.main(json!({}), json!({"receive":true,"height":900}));
    assert_eq!(all(&first, "card").len(), 60);
    assert!(!first.to_string().contains("\"Next\""), "no page buttons");
    let more = all(&first, "more");
    assert_eq!(more.len(), 1);
    let next = phone.screen(more[0][1].clone(), json!({}), json!({"receive":true}), json!({})).unwrap();
    assert_eq!(next["state"]["limit"], 120);
    let grown = phone.main(next["state"].clone(), json!({"receive":true}));
    let cards = all(&grown, "card");
    assert_eq!(cards.len(), 120);
    assert_eq!(cards[0][7][1], "+17025550149", "the newest stays on top");
    let last = phone.main(json!({"limit":180}), json!({"receive":true}));
    assert_eq!(all(&last, "card").len(), 150);
    assert!(all(&last, "more").is_empty());
}

#[test]
fn leaving_a_conversation_returns_to_the_same_list_state() {
    let phone = Phone::new();
    phone.text(ALICE, "pizza", 1000, "SMS", 0);
    let open = phone
        .screen(json!(["thread", ALICE, "SMS"]), json!({"search":"pizza","limit":120}), json!({}), json!({}))
        .unwrap();
    assert_eq!(open["state"]["thread"], ALICE);
    assert_eq!(open["state"]["limit"], 120);
    let back = phone.screen(json!(["back"]), open["state"].clone(), json!({}), json!({})).unwrap();
    assert_eq!(back["state"]["thread"], "");
    assert_eq!(back["state"]["search"], "pizza", "search survives closing the conversation");
    assert_eq!(back["state"]["limit"], 120, "loaded rows survive so the scroll position can be restored");
}

#[test]
fn ai_auto_reply_turns_on_without_the_default_sms_role_and_stays_on() {
    let phone = Phone::new();
    phone.text(ALICE, "hi", 1000, "Sent", 0);
    let saved = phone.screen(
        json!(["agentSave", ALICE, ""]),
        json!({}),
        json!({"primary":false,"filters":{}}),
        json!({"take":2,"goal":"Keep it short"}),
    );
    assert!(saved.is_ok(), "{saved:?}");
    let cfg = phone.background(json!(["agentRead", ALICE]), json!({}));
    assert_eq!(cfg[0], "AUTO_REPLY");
    assert_eq!(cfg[1], "Keep it short");
    // Replying yourself counts as stepping in: the count resets but AI stays on.
    phone.background(json!(["manual", ALICE]), json!({"override":false}));
    assert_eq!(phone.background(json!(["agentRead", ALICE]), json!({}))[0], "AUTO_REPLY");
    let screen = phone.main(json!({"thread":ALICE,"source":"SMS"}), json!({}));
    assert!(screen.to_string().contains("AI auto-reply: on"));
    assert!(screen.to_string().contains("Reply now"), "Reply now is offered while AI is on");
    // The optional manual override still switches it off when chosen.
    phone.background(json!(["manual", ALICE]), json!({"override":true}));
    assert_eq!(phone.background(json!(["agentRead", ALICE]), json!({}))[0], "OFF");
}

#[test]
fn turning_ai_on_answers_the_latest_unanswered_message_immediately() {
    let phone = Phone::new();
    phone.text(ALICE, "Hello there", 1000, "Sent", 0);
    let id = phone.text(ALICE, "Can you meet tomorrow?", 2000, "SMS", 0);
    let done = phone.background(json!(["agentWrite", ALICE, "AUTO_REPLY", "", ""]), json!({}));
    assert_eq!(done["queued"], true, "{done}");
    let queued = phone.sql("SELECT id FROM replies WHERE phone=?", &json!([ALICE]));
    assert_eq!(queued[0][0], id);
    assert!(phone.calls.borrow().iter().any(|c| c[0] == "schedule"));
    // Nothing to answer when the newest message is one you sent.
    phone.text(BOB, "Thanks!", 3000, "Sent", 0);
    let idle = phone.background(json!(["agentWrite", BOB, "AUTO_REPLY", "", ""]), json!({}));
    assert_eq!(idle["queued"], false);
}

#[test]
fn incoming_texts_reach_the_agent_without_the_default_sms_role() {
    let phone = Phone::new();
    phone.background(json!(["agentWrite", ALICE, "DRAFT_ONLY", "", ""]), json!({}));
    let id = phone.text(ALICE, "Are you free Friday?", 5000, "SMS", 0);
    phone.exec("INSERT INTO delivery VALUES(?,?)", &json!([id, 0]));
    phone.background(json!(["finish", id]), json!({"primary":false,"hold":true}));
    let queued = phone.sql("SELECT id FROM replies WHERE phone=?", &json!([ALICE]));
    assert_eq!(queued[0][0], id, "companion mode still plans a reply");
}

#[test]
fn junk_alerts_follow_the_junk_notification_switch() {
    let decision = crate::phone::handle(&json!({"op":"delivery","category":4,"quarantine":true})).unwrap();
    assert_eq!(decision["alert"], true, "junk is offered to the per-category alert switch");
    let phone = Phone::new();
    let alerts = phone.screen(json!(["alerts"]), json!({}), json!({"alert4":true}), json!({})).unwrap();
    let switches = all(&alerts["effects"], "switch");
    let junk = switches.iter().find(|s| s[1] == "alert4").unwrap();
    assert_eq!(junk[3], true);
    let off = phone.screen(json!(["alerts"]), json!({}), json!({}), json!({})).unwrap();
    let junk = all(&off["effects"], "switch").into_iter().find(|s| s[1] == "alert4").unwrap().clone();
    assert_eq!(junk[3], false, "junk alerts stay off until switched on");
}

#[test]
fn screenshots_are_allowed_until_privacy_is_switched_on() {
    let phone = Phone::new();
    let privacy = phone
        .screen(json!(["settingsGroup", "Privacy"]), json!({}), json!({}), json!({}))
        .unwrap();
    let toggle = all(&privacy["effects"], "switch")[0].clone();
    assert_eq!(toggle[1], "privacyScreen");
    assert_eq!(toggle[3], false);
}

#[test]
fn settings_are_a_few_groups_that_reach_every_screen() {
    let phone = Phone::new();
    let top = phone.screen(json!(["settings"]), json!({}), json!({}), json!({})).unwrap();
    let groups = all(&top["effects"], "button");
    assert_eq!(groups.len(), 6);
    let mut reached = vec![];
    for g in groups {
        let sheet = phone.screen(g[2].clone(), json!({}), json!({"filters":{}}), json!({})).unwrap();
        for b in all(&sheet["effects"], "button") {
            reached.push(b[2][0].clone());
        }
        for t in all(&sheet["effects"], "switch") {
            reached.push(t[1].clone());
        }
    }
    for key in ["alerts", "models", "smart", "filterSettings", "areas", "calls", "setup", "smsRole", "data", "diagnostics", "media", "queue", "welcome", "chats", "background", "notification"] {
        assert!(reached.contains(&json!(key)), "{key} unreachable from settings");
    }
    for key in ["privacyScreen", "manualOverride", "attack", "archive", "localJunk"] {
        assert!(reached.contains(&json!(key)), "{key} switch missing");
    }
}

#[test]
fn reply_now_answers_the_latest_message_and_explains_when_it_cannot() {
    let phone = Phone::new();
    let off = phone.screen(json!(["replyNow", ALICE]), json!({}), json!({}), json!({}));
    assert!(off.unwrap_err().contains("Turn on AI"));
    phone.background(json!(["agentWrite", ALICE, "AUTO_REPLY", "", ""]), json!({}));
    let id = phone.text(ALICE, "What time works?", 2000, "SMS", 0);
    let view = phone.screen(json!(["replyNow", ALICE]), json!({}), json!({}), json!({})).unwrap();
    assert!(view.to_string().contains("Writing a reply now"));
    assert_eq!(phone.sql("SELECT id FROM replies WHERE phone=?", &json!([ALICE]))[0][0], id);
    phone.text(ALICE, "never mind", 3000, "Sent", 0);
    let idle = phone.screen(json!(["replyNow", ALICE]), json!({}), json!({}), json!({})).unwrap();
    assert!(idle.to_string().contains("Nothing to answer"));
}

#[test]
fn sending_from_the_reply_box_sends_and_jumps_to_the_newest_message() {
    let phone = Phone::new();
    phone.text(ALICE, "hi", 1000, "SMS", 0);
    let view = phone
        .screen(json!(["quickSend", ALICE]), json!({"thread":ALICE,"source":"SMS"}), json!({"send":true,"primary":false}), json!({"body":"  On my way "}))
        .unwrap();
    assert!(phone.calls.borrow().iter().any(|c| *c == json!(["send", ALICE, "On my way"])));
    let effects = view["effects"].to_string();
    assert!(effects.contains("toEnd"));
    let empty = phone.screen(json!(["quickSend", ALICE]), json!({}), json!({"send":true}), json!({"body":"  "}));
    assert!(empty.is_err(), "an empty message is not sent");
}

#[test]
fn as_default_app_a_normal_text_is_published_to_the_system_inbox() {
    let phone = Phone::new();
    let id = phone.text(BOB, "Default mode delivery check", 5000, "SMS", 2);
    phone.exec("INSERT INTO delivery VALUES(?,?)", &json!([id, 0]));
    phone.exec("INSERT INTO local_sms VALUES(?,?)", &json!([id, 1]));
    phone.background(json!(["finish", id]), json!({"primary":true,"hold":true}));
    assert!(phone.calls.borrow().iter().any(|c| c[0] == "publish"), "{:?}", phone.calls.borrow());
    assert!(phone.sql("SELECT 1 FROM local_sms", &json!([])).as_array().unwrap().is_empty());
}

#[test]
fn every_screen_agrees_when_the_app_holds_the_sms_role() {
    let phone = Phone::new();
    let held = json!({"primary": true});
    phone.screen(json!(["smsRole"]), json!({}), held.clone(), json!({})).unwrap();
    assert!(phone.calls.borrow().iter().any(|c| c[0] == "defaultApps"));
    let role = phone.screen(json!(["smsRole"]), json!({}), held.clone(), json!({})).unwrap().to_string();
    assert!(!role.contains("Apply"), "{role}");
    let setup = phone.screen(json!(["welcome"]), json!({}), held.clone(), json!({})).unwrap().to_string();
    assert!(setup.contains("SMS default enabled") && !setup.contains("Make default SMS app"), "{setup}");
    let not_held = phone.screen(json!(["welcome"]), json!({}), json!({"primary": false}), json!({})).unwrap().to_string();
    assert!(not_held.contains("Make default SMS app"), "{not_held}");
}

#[test]
fn default_status_comes_from_one_role_manager_check() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/android");
    let delivery = std::fs::read_to_string(format!("{dir}/Delivery.java")).unwrap();
    let body = &delivery[delivery.find("static boolean primary(").unwrap()..];
    let body = &body[..body.find("
  }").unwrap()];
    let held = body.find("isRoleHeld(android.app.role.RoleManager.ROLE_SMS)").expect("RoleManager is the source of truth");
    let fallback = body.find("getDefaultSmsPackage").expect("Telephony fallback");
    assert!(held < fallback, "RoleManager must be checked before the Telephony fallback");
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let src = std::fs::read_to_string(&path).unwrap();
        let src = if path.ends_with("Delivery.java") { src.replace(body, "") } else { src };
        assert!(!src.contains("ROLE_SMS)") || src.contains("createRequestRoleIntent(RoleManager.ROLE_SMS)") || src.contains("isRoleAvailable(RoleManager.ROLE_SMS)"), "{path:?} checks the SMS role itself; use Delivery.primary");
        assert!(!src.contains("getPackageName().equals(Telephony.Sms.getDefaultSmsPackage"), "{path:?} checks default status itself; use Delivery.primary");
        assert!(!src.contains("static boolean primary") && !src.contains("primaryCache"), "{path:?} must not cache default status");
    }
}

#[test]
fn a_new_message_finds_a_contact_by_name_and_opens_its_conversation() {
    let mut phone = Phone::new();
    phone.names = json!({"+17025550101": "Alice Smith"});
    phone.text("+17025550101", "Earlier text", 1000, "SMS", 0);
    let found = phone.screen(json!(["findContact"]), json!({}), json!({}), json!({"to": "ali"})).unwrap();
    let choice = all(&found["effects"], "button")[0].clone();
    assert_eq!(choice[1], "Alice Smith · +17025550101");
    let open = phone.screen(choice[2].clone(), json!({}), json!({"send": true}), json!({})).unwrap();
    assert_eq!(open["state"]["thread"], "+17025550101");
    let typed = phone.screen(json!(["openTo"]), json!({}), json!({}), json!({"to": "(702) 555-0199"})).unwrap();
    assert_eq!(typed["state"]["thread"], "+17025550199");
}

#[test]
fn the_conversation_shows_send_progress_like_a_texting_app() {
    let phone = Phone::new();
    let old = phone.text(BOB, "Earlier sent", 1000, "Sent", 0);
    phone.exec("UPDATE messages SET reason='Sent to network' WHERE id=?", &json!([old]));
    let failed = phone.text(BOB, "Did not go", 2000, "Sent", 0);
    phone.exec("UPDATE messages SET reason='Send failed' WHERE id=?", &json!([failed]));
    let latest = phone.text(BOB, "Going out", 3000, "Sent", 0);
    phone.exec("UPDATE messages SET reason='Sending' WHERE id=?", &json!([latest]));
    let view = phone.main(json!({"thread": BOB, "source": "SMS"}), json!({}));
    let status: Vec<V> = all(&view, "bubble").iter().map(|b| b[6].clone()).collect();
    assert_eq!(status, vec![json!(""), json!("Not sent"), json!("Sending…")]);
    phone.exec("UPDATE messages SET reason='Sent to network' WHERE id=?", &json!([latest]));
    let view = phone.main(json!({"thread": BOB, "source": "SMS"}), json!({}));
    let status: Vec<V> = all(&view, "bubble").iter().map(|b| b[6].clone()).collect();
    assert_eq!(status, vec![json!(""), json!("Not sent"), json!("Sent")]);
}

#[test]
fn the_ai_says_why_it_skips_and_the_reply_limit_is_a_setting() {
    let base = json!({"op":"reply_policy","mode":"AUTO_REPLY","number":"+17025550101","category":0,"latest":true,"now":1,"body":"Lunch tomorrow?","streak":3});
    let paused = crate::phone::handle(&base).unwrap();
    assert_eq!(paused["allowed"], false);
    assert!(s(&paused["reason"]).starts_with("Paused: 3 replies"), "{paused}");
    let mut unlimited = base.clone();
    unlimited["limit"] = json!(0);
    assert_eq!(crate::phone::handle(&unlimited).unwrap()["allowed"], true);
    let mut code = base.clone();
    code["streak"] = json!(0);
    code["body"] = json!("Your verification code is 123456");
    assert!(s(&crate::phone::handle(&code).unwrap()["reason"]).starts_with("Skipped:"));
    let phone = Phone::new();
    let limit = phone.screen(json!(["settingsGroup", "AI replies"]), json!({}), json!({"aiMaxReplies": 0}), json!({})).unwrap().to_string();
    assert!(limit.contains("AI replies in a row: unlimited"), "{limit}");
}

#[test]
fn a_blocked_area_code_spares_contacts_but_blocks_strangers() {
    let rules = json!([["Area", "702", 4]]);
    let text = |n: &str| crate::run(&json!({"op":"classify","message":[n,"Are we still on for lunch?"],"rules":rules})).unwrap();
    let stranger = text("+17025550177");
    assert_eq!(stranger["category"], 4);
    let policy = |known: bool| crate::run(&json!({"op":"phone_policy","number":"+17025550101","known":known,"rules":rules})).unwrap();
    let contact = crate::run(&json!({"op":"inbound","decision":text("+17025550101"),"policy":policy(true)})).unwrap();
    assert_eq!(contact["category"], 0, "{contact}");
    let unknown = crate::run(&json!({"op":"inbound","decision":stranger,"policy":policy(false)})).unwrap();
    assert_eq!(unknown["category"], 4);
    let call = |known: bool| policy(known)["action"].clone();
    assert_eq!(call(false), "Reject");
    assert_eq!(call(true), "Ring");
}
