use super::*;
pub(super) const PROVIDERS: [&str; 3] = ["Server", "OpenAI", "Anthropic"];
const MODES: [&str; 3] = ["first", "together", "local"];
const LABELS: [&str; 3] = ["Device first", "Second opinion", "Local only"];
const DETAILS: [&str; 3] = [
    "Try AICore first. If it is unavailable, preview a configured model or use the offline guide.",
    "Ask AICore, then preview a second review with the local answer included.",
    "Use AICore and the offline guide. No provider requests.",
];

const SETTING_GROUPS: [(&str, &str); 6] = [
    ("Notifications", "Alerts for each category, including Junk"),
    ("AI replies", "Conversation agent, models and providers"),
    ("Spam filtering", "Junk handling, rules, area codes, calls"),
    ("Privacy", "Screenshots and screen recording"),
    ("Setup & access", "Permissions, default SMS app, MMS"),
    ("Data & diagnostics", "History, backup, logs"),
];
impl Ui<'_> {
    pub(super) fn read_access(&mut self, import: bool) -> Result<bool> {
        if flag(&self.p["read"]) {
            return Ok(true);
        }
        self.call(json!([
            "permission",
            "READ_SMS",
            if import { 13 } else { 14 }
        ]))?;
        if !import {
            self.toast("After allowing SMS access, try again.");
        }
        Ok(false)
    }
    fn setup(&mut self) {
        self.show(
            "Message access",
            vec![
                note("Filter messages locally. Try the examples before granting access. No area codes are blocked by default."),
                primary("Try sample messages", json!(["test"])),
                button(
                    if flag(&self.p["receive"]) { "Incoming SMS enabled" } else { "Enable incoming SMS" },
                    json!(["permission", "RECEIVE_SMS", 11]),
                ),
                link("Notification permission & channels", "notification"),
                link("Area codes", "areas"),
                link("Smart filtering", "smart"),
                link("History & backup", "data"),
                link("Chat apps & duplicate alerts", "chats"),
                link("Models", "models"),
                link("Ask for setup help", "ask"),
            ],
        );
    }
    fn smart(&mut self) {
        let monitor = flag(&self.p["mms"]);
        let mut n = vec![
            self.option("smart", "Classify intent on this phone", true),
            self.option("conversation", "Consider my earlier replies", true),
            self.option("deviceIntent", "Review with AICore", true),
            link("Background & models", "background"),
            self.option("smartJunk", "Move likely unsolicited messages to Junk", true),
            note("Local filtering runs on arrival. Eligible unread texts get a second check. See Background & models for pending reviews, retries and the optional model server."),
        ];
        if self.p["filters"]["automatic"] == false {
            n.push(accent("Built-in checks are paused in Filter settings."));
        }
        n.extend([
            accent("MMS text"),
            note("Monitoring saves a filtered copy of text downloaded by another default app. As default, Spam Denied offers manual carrier downloads under MMS attachments."),
            button(if monitor { "Stop monitoring MMS text" } else { "Monitor new MMS text" }, json!(["monitor", !monitor])),
            button("Check latest MMS", json!(["latest", true])),
            button("Check latest SMS", json!(["latest", false])),
        ]);
        self.show("Smart filtering", n);
    }
    fn models(&mut self) {
        let i = MODES.iter().position(|m| *m == self.p["mode"]).unwrap_or(0);
        let mut n = vec![
            accent("On this phone  ·  AICore"),
            json!([
                "status",
                "device",
                if s(&self.p["device"]).is_empty() {
                    "The system selects the available model."
                } else {
                    s(&self.p["device"])
                }
            ]),
            button("Check device model", task(json!(["check", false]))),
            button("Download if available", task(json!(["check", true]))),
            link("Background & models", "background"),
            link("Smart filtering", "smart"),
            self.toggle("auto", "Explain message when opened", false),
            accent("How to answer questions"),
            link(&format!("{}   ▾", LABELS[i]), "modes"),
            note(DETAILS[i]),
            accent("Optional providers"),
            note("Keys use Android Keystore. Assistant requests show a preview. Background & models separately controls automatic review."),
        ];
        for id in PROVIDERS {
            let active = flag(&self.p["configured"][id]);
            let model = if active {
                s(&self.p[format!("model{id}")])
            } else {
                "Set up"
            };
            n.push(button(
                format!(
                    "{id}  ·  {model}{}",
                    if active && self.p["preferred"] == id {
                        "  ✓"
                    } else {
                        ""
                    }
                ),
                json!(["provider", id]),
            ));
        }
        self.show("Models", n);
    }
    fn provider(&mut self, id: &str) -> Result {
        if !PROVIDERS.contains(&id) {
            return Err("Unknown provider".into());
        }
        let server = id == "Server";
        let mut n = vec![];
        if server {
            n.push(note("OpenAI-compatible endpoint or Ollama /api/chat. A stable alias follows model changes on the server."));
            n.push(field(
                "url",
                "Chat endpoint",
                s(&self.p["serverUrl"]),
                "url",
            ));
        }
        let model = s(&self.p[format!("model{id}")]);
        n.push(field("model", "Exact model ID", model, "single"));
        n.push(field(
            "key",
            if flag(&self.p["stored"][id]) {
                "Stored key · leave blank to keep"
            } else {
                "API key"
            },
            "",
            "secret",
        ));
        if id == "OpenAI" {
            n.push(check(
                "responses",
                "Use Responses API",
                self.p["responses"].as_bool().unwrap_or(model.is_empty()),
                V::Null,
            ));
            n.push(note("Turn off for Chat Completions models."));
        }
        n.push(primary(
            "Save as preferred model",
            json!(["saveProvider", id]),
        ));
        if flag(&self.p["configured"][id]) {
            n.push(button("Forget provider", json!(["forget", id])));
        }
        self.show(if server { "Model server" } else { id }, n);
        Ok(())
    }
    fn background_settings(&mut self) -> Result {
        let status = self.call(json!(["jobStatus"]))?;
        let mut n = vec![
            json!(["live", ["jobStatus"], status]),
            self.option("backgroundAI", "Review while app is closed", true),
            self.option("reviewAlerts", "Notify if review is delayed", true),
            button("Model server", json!(["provider", "Server"])),
        ];
        let connection = s(&self.p["connection"]);
        if connection.is_empty() {
            n.push(note("No preferred connection or local only selected."));
        } else {
            n.push(note(connection));
            n.push(note("Fallback asks the server if AICore fails or is unsure. Parallel asks both. Either sends eligible new message text with common identifiers masked and a prior-reply indicator. Phone only stops automatic server use."));
            let mode = s(&self.p["route"]);
            n.push(line(
                [
                    ("Phone only", ""),
                    ("Fallback", "fallback"),
                    ("Parallel", "both"),
                ]
                .iter()
                .map(|(t, k)| json!(["button", t, ["route", k, connection], mode == *k]))
                .collect(),
            ));
        }
        n.push(note(
            "Test with a built-in recruiting ad or a reply to an application. Background tests minimize this app for at least 10 seconds.",
        ));
        n.push(check("reply", "Use application reply", false, V::Null));
        if !connection.is_empty() {
            n.push(button(
                "Test fallback in background",
                json!(["probe", "fallback"]),
            ));
            n.push(button("Test both in background", json!(["probe", "both"])));
            n.push(button("Test both here", json!(["probe", "here"])));
        }
        n.extend([
            button("Test AICore in background", json!(["probe", ""])),
            link("Check pending reviews", "drain"),
            link("All model settings", "models"),
        ]);
        self.show("Background & models", n);
        Ok(())
    }
    fn diagnostics(&mut self) -> Result {
        let count = self.query(
            "SELECT count(*) FROM rules WHERE enabled=1 AND kind NOT IN ('Calls','PresetArchive')",
            json!([]),
        )?;
        let p = &self.p;
        let f = &p["filters"];
        let smart = f["automatic"] != false && f["smart"] != false;
        let mut info = format!(
            "Rust {}  ·  {}\n{} rules  ·  {} CPU threads",
            env!("CARGO_PKG_VERSION"),
            s(&p["abi"]),
            count[0][0],
            p["cpu"]
        );
        for (t, b) in [
            ("Smart filtering", smart),
            ("AICore intent review", smart && f["deviceIntent"] != false),
            ("MMS text monitoring", flag(&p["mms"])),
            ("SMS permission", flag(&p["receive"])),
            ("History access", flag(&p["read"])),
            ("Notification listener", flag(&p["listening"])),
            ("Alerts", flag(&p["alerts"])),
        ] {
            info.push_str(&format!("\n{t}    {}", if b { "on" } else { "off" }));
        }
        for (t, k) in [("Device", "device"), ("Last issue", "last")] {
            if !s(&p[k]).is_empty() {
                info.push_str(&format!("\n{t}    {}", s(&p[k])));
            }
        }
        self.set("status", json!(info));
        Ok(())
    }
    pub(super) fn settings(&mut self, a: &V) -> Result {
        let key = s(&a[0]);
        let id = s(&a[1]);
        match key {
            "setup" => self.setup(),
            "settings" => self.show(
                "Settings",
                SETTING_GROUPS
                    .iter()
                    .map(|(name, detail)| {
                        json!(["button", format!("{name}\n{detail}"), ["settingsGroup", name], false])
                    })
                    .collect(),
            ),
            "settingsGroup" => {
                let name = s(&a[1]).to_string();
                let n = match name.as_str() {
                    "Notifications" => vec![
                        link("Alert categories", "alerts"),
                        link("Notification permission & channels", "notification"),
                        link("Chat apps & duplicate alerts", "chats"),
                    ],
                    "AI replies" => vec![
                        note("Turn AI on inside a conversation with the AI button. Spam Denied does not have to be the default SMS app for AI replies."),
                        self.toggle("manualOverride", "Turn AI off when I reply myself", false),
                        link(
                            &match self.p["aiMaxReplies"].as_i64().unwrap_or(3) {
                                0 => "AI replies in a row: unlimited".to_owned(),
                                n => format!("AI replies in a row: {n}"),
                            },
                            "aiLimit",
                        ),
                        link("Models", "models"),
                        link("Background & models", "background"),
                    ],
                    "Spam filtering" => vec![
                        self.toggle("attack", "Under attack", false),
                        self.toggle("archive", "Auto-archive new junk", false),
                        self.toggle("localJunk", "Keep new junk only in Spam Denied", true),
                        note("Keeping junk out of the system inbox requires the default SMS role. Held texts stay recoverable here."),
                        link("Smart filtering", "smart"),
                        link("Filter settings", "filterSettings"),
                        link("Area codes", "areas"),
                        link("Calls and spam lists", "calls"),
                    ],
                    "Privacy" => vec![
                        self.toggle("privacyScreen", "Block screenshots and screen recording", false),
                        note("Off by default. Turn on to hide Spam Denied from screenshots, screen recording and the recent apps preview."),
                    ],
                    "Setup & access" => vec![
                        link("Guided setup", "welcome"),
                        if flag(&self.p["battery"]) {
                            note("Battery optimization is off for Spam Denied, so texts and alerts arrive while the phone is closed.")
                        } else {
                            link("Allow texts while the phone is closed", "battery")
                        },
                        link("Message access", "setup"),
                        link("Default SMS app", "smsRole"),
                        link("MMS attachments", "media"),
                        link("Delivery queue", "queue"),
                    ],
                    "Data & diagnostics" => vec![
                        link("Data & history", "data"),
                        link("Diagnostics", "diagnostics"),
                    ],
                    _ => return Err("Unknown settings group".into()),
                };
                self.show(&name, n);
            }
            "smart" => self.smart(),
            "monitor" => {
                if !flag(&a[1]) || self.read_access(false)? {
                    self.call(a.clone())?;
                    self.p["mms"] = a[1].clone();
                    self.close(1);
                    self.smart();
                }
            }
            "alerts" => self.show("SMS alerts", CATS.iter().enumerate().map(|(i, t)| self.toggle(&format!("alert{i}"), t, i != 4 && i != 1)).collect()),
            "chats" => self.show(
                "Notification access",
                vec![
                    note("Android grants broad access. Only selected apps’ message notifications enter your Hub. Dismissal occurs after posting and may not prevent a sound."),
                    link(if flag(&self.p["listening"]) { "Manage listener access" } else { "Grant notification access" }, "listener"),
                    self.toggle("dismiss", "Dismiss all default SMS alerts", false),
                    self.toggle("mute", "Dismiss suspected junk alerts", false),
                    self.toggle("hub", "Hub · include chat notifications", false),
                    link("Select chat apps", "apps"),
                ],
            ),
            "apps" => {
                let apps = self.call(json!(["apps"]))?;
                self.show("Chat sources", items(&apps).iter().map(|app| self.toggle(&format!("app:{}", s(&app[0])), s(&app[1]), false)).collect());
            }
            "smsRole" => {
                if flag(&self.p["primary"]) {
                    self.call(json!(["defaultApps"]))?;
                } else {
                    self.confirm(
                        "Default SMS app",
                        "Receive, filter and send SMS here. MMS downloads are manual. Sending MMS and using RCS require a compatible app.",
                        json!(["requestRole"]),
                    );
                }
            }
            "aiLimit" => self.show(
                "AI replies in a row",
                [1, 3, 5, 10, 0]
                    .iter()
                    .map(|n| button(if *n == 0 { "Unlimited".to_owned() } else { n.to_string() }, json!(["aiLimitSet", n])))
                    .chain([note("After this many AI replies without a reply from you, the AI pauses and says so in the conversation.")])
                    .collect(),
            ),
            "aiLimitSet" => {
                self.store(json!({"aiMaxReplies": a[1]}))?;
                self.close(1);
                self.refresh();
            }
            "battery" => {
                self.call(json!(["battery"]))?;
            }
            "permission" | "notification" | "listener" | "requestRole" | "permissions" | "drain" => {
                self.call(a.clone())?;
            }
            "permissionDenied" => self.confirm("Permission unavailable", "Open app permissions to enable this feature. Other tools remain available.", json!(["permissions"])),
            "data" => self.show(
                "Data & history",
                vec![
                    link("Test recent SMS", "recent"),
                    link("Import received and sent SMS", "import"),
                    button("Reclassify history", task(json!(["preview", null, -1]))),
                    button("Archive", json!(["nav", "Archive"])),
                    note("CSV and configuration exports are readable. Encrypted backups include messages, rules and preferences. Keys stay on this device."),
                    button("Export CSV", json!(["document", 1])),
                    button("Encrypted backup", json!(["password", 2])),
                    button("Merge backup", json!(["password", 4])),
                    button("Export configuration", json!(["document", 3])),
                ],
            ),
            "import" => {
                if self.read_access(true)? {
                    self.out.push(task(json!(["history"])));
                }
            }
            "history" => {
                let count = self.call(a.clone())?;
                self.toast(&format!("{count} messages added"));
                self.refresh();
            }
            "password" => self.show(
                "Backup password",
                vec![
                    field("password", "Password", "", "secret"),
                    primary(if a[1] == 4 { "Merge messages, rules & settings" } else { "Choose destination" }, json!(["document", a[1]])),
                ],
            ),
            "document" => {
                let pw = s(&self.fields["password"]).to_owned();
                if a[1] == 2 || a[1] == 4 {
                    if pw.is_empty() {
                        return Err("Enter a password".into());
                    }
                    self.close(1);
                }
                self.call(json!(["document", a[1], pw]))?;
            }
            "diagnostics" => self.show(
                "Live configuration",
                vec![
                    json!(["live", ["status"], "Checking…"]),
                    button("Apply rules to history", task(json!(["preview", null, -1]))),
                    button("Export configuration", json!(["document", 3])),
                ],
            ),
            "status" => self.diagnostics()?,
            "jobStatus" => {
                let value = self.call(a.clone())?;
                self.set("status", value);
            }
            "models" => self.models(),
            "check" => {
                let state = self.call(a.clone())?;
                self.store(json!({"device":state}))?;
                self.set("device", state);
            }
            "modes" => self.show("Review mode", LABELS.iter().enumerate().map(|(i, title)| button(title, json!(["mode", MODES[i]]))).collect()),
            "mode" => {
                self.store(json!({"mode":id}))?;
                if id == "local" {
                    self.call(json!(["clearRoute"]))?;
                }
                self.close(2);
                self.models();
            }
            "provider" => {
                self.close(1);
                self.provider(id)?;
            }
            "forget" => self.confirm("Forget provider", &format!("Remove the saved {id} model and key?"), json!(["forgetProvider", id])),
            "saveProvider" | "forgetProvider" => {
                if !PROVIDERS.contains(&id) {
                    return Err("Unknown provider".into());
                }
                if key == "saveProvider" {
                    let model = s(&self.fields["model"]).trim().to_owned();
                    required(&model, "Enter the model ID")?;
                    let secret = s(&self.fields["key"]).trim().to_owned();
                    let stored = flag(&self.p["stored"][id]);
                    let url = if id == "Server" { self.call(json!(["endpoint", self.fields["url"]]))? } else { json!("") };
                    if id == "Server" && stored && secret.is_empty() && url != self.p["serverUrl"] {
                        return Err("Enter the key for the new endpoint or forget the previous connection".into());
                    }
                    if id != "Server" && !stored && secret.is_empty() {
                        return Err("Enter an API key".into());
                    }
                    self.call(json!(["connection", id, model, secret, url, self.fields["responses"]]))?;
                    self.set("key", json!(""));
                } else {
                    self.call(json!(["connection", id]))?;
                }
                self.close(1);
                self.out.push(json!(["dispatch", ["models"]]));
            }
            "background" => self.background_settings()?,
            "route" => {
                if a[2] != self.p["connection"] {
                    return Err("Connection changed. Reopen this screen.".into());
                }
                if id.is_empty() {
                    self.call(json!(["clearRoute"]))?;
                } else if self.p["route"] != id {
                    self.call(a.clone())?;
                }
                self.p["route"] = a[1].clone();
                self.close(1);
                self.background_settings()?;
            }
            "probe" => {
                self.call(json!(["probe", id, flag(&self.fields["reply"])]))?;
            }
            _ => return Err(format!("Unknown action {key}")),
        }
        Ok(())
    }
}
