use super::*;
const COLUMNS: &str = "sender,body,category,stamp,source,reason,seen,archived,id";
const SOURCE: &str = "CASE WHEN source='Sent' THEN 'SMS' ELSE source END";

fn selection(nav: &V, p: &V) -> (String, Vec<String>) {
    let page = s(&nav["page"]);
    let mut sql = format!(
        " FROM messages WHERE archived={}",
        u8::from(page == "Archive")
    );
    sql.push_str(" AND id NOT IN (SELECT id FROM delivery)");
    let mut args = vec![];
    match page {
        "Junk" => sql.push_str(" AND category=4"),
        "Archive" => (),
        _ => sql.push_str(" AND category!=4"),
    }
    if !flag(&p["hub"]) || p["source"] == "SMS" {
        sql.push_str(" AND source IN ('SMS','MMS','Sent')");
    } else if p["source"] == "Chats" {
        sql.push_str(" AND source NOT IN ('SMS','MMS','Sent')");
    }
    let f = s(&nav["filter"]);
    if f == "Unread" {
        sql.push_str(" AND seen=0");
    } else if let Some(i) = CATS.iter().position(|t| t == &f) {
        sql.push_str(&format!(" AND category={i}"));
    }
    if !s(&nav["thread"]).is_empty() {
        sql.push_str(&format!(" AND sender=? AND ({SOURCE})=?"));
        args.push(s(&nav["thread"]).into());
        args.push(
            if nav["source"] == "Sent" {
                "SMS"
            } else {
                s(&nav["source"])
            }
            .into(),
        );
    }
    let search = s(&nav["search"]);
    if !search.is_empty() {
        sql.push_str(" AND (instr(lower(sender),lower(?))>0 OR instr(lower(body),lower(?))>0)");
        args.extend([search.to_string(), search.to_string()]);
    }
    (sql, args)
}

impl Ui<'_> {
    fn messages(&mut self) -> Result<Nodes> {
        let f = s(&self.nav["filter"]);
        let thread = !s(&self.nav["thread"]).is_empty();
        let searching = !s(&self.nav["search"]).is_empty();
        let group = self.p["group"] != false;
        let mut n = vec![line(vec![
            if f.is_empty() {
                link("Filters", "filters")
            } else {
                primary(f, json!(["filters"]))
            },
            if searching {
                primary("Clear", json!(["search"]))
            } else {
                link("Search", "search")
            },
            if group {
                primary(if thread { "Return" } else { "Threads" }, json!(["group"]))
            } else {
                link(if thread { "Return" } else { "Singles" }, "group")
            },
        ])];
        let (sql, params) = selection(&self.nav, &self.p);
        let group = group && !thread;
        let by = if group {
            format!(" GROUP BY sender,{SOURCE}")
        } else {
            String::new()
        };
        let total = num(&self.query(
            &format!("SELECT count(*) FROM (SELECT 1{sql}{by})"),
            json!(params),
        )?[0][0]);
        let size = ((num(&self.p["height"]) - 290) / 108).clamp(2, 18);
        let mut offset = num(&self.nav["offset"]).max(0);
        if offset >= total {
            offset = 0;
            self.nav["offset"] = json!(0);
        }
        let extra = if group {
            "count(*),max(printf('%020d:%020d',stamp,id))"
        } else {
            "1"
        };
        let rows=self.query(&format!("SELECT {COLUMNS},{extra}{sql}{by} ORDER BY stamp DESC,id DESC LIMIT {size} OFFSET {offset}"),json!(params))?;
        if total == 0 {
            let access = flag(&self.p["receive"]);
            let title = if !access {
                "Incoming SMS is off"
            } else if self.nav["page"] == "Junk" {
                "No junk here"
            } else {
                "No matching messages"
            };
            let hint = if access {
                "Try another filter or import previous texts."
            } else {
                "Try a sample in Test or enable SMS access."
            };
            n.push(json!([
                "empty",
                title,
                hint,
                if access {
                    primary("Data & history", json!(["data"]))
                } else {
                    primary("Set up access", json!(["setup"]))
                }
            ]));
        }
        for m in items(&rows) {
            let copies = num(&m[9]);
            let source = s(&m[4]);
            let from = s(&m[0]);
            let heading = format!(
                "{}{}{}",
                if m[6] == 0 { "•  " } else { "" },
                from,
                if copies > 1 {
                    format!("  ({copies})")
                } else {
                    String::new()
                }
            );
            let act = if copies > 1
                || (group && matches!(source, "SMS" | "Sent") && self.nav["page"] != "Junk")
            {
                json!(["thread", from, source])
            } else {
                json!(["view", m[8]])
            };
            n.push(json!([
                "card",
                heading,
                cat(&m[2]),
                m[2],
                m[1],
                m[3],
                source,
                act
            ]));
        }
        if total > size {
            n.push(line(vec![
                json!(["button", "Back", ["page", offset - size], false, offset > 0]),
                label(
                    format!("{}–{} / {}", offset + 1, (offset + size).min(total), total),
                    12,
                    "soft",
                ),
                json!([
                    "button",
                    "Next",
                    ["page", offset + size],
                    false,
                    offset + size < total
                ]),
            ]));
        }
        Ok(n)
    }
    fn stats(&mut self) -> Result<Nodes> {
        let stats = self.query(
            "SELECT count(*),coalesce(sum(stamp>=?),0),coalesce(sum(category=4),0) FROM messages",
            json!([self.p["midnight"]]),
        )?;
        let total = num(&stats[0][0]);
        let mut n = vec![line(
            ["Total", "Today", "Junk"]
                .iter()
                .enumerate()
                .map(|(i, t)| {
                    label(
                        format!("{}\n{t}", num(&stats[0][i])),
                        17,
                        if i == 2 { "accent" } else { "ink" },
                    )
                })
                .collect(),
        )];
        let mut counts = [0; 5];
        for row in items(&self.query(
            "SELECT category,count(*) FROM messages GROUP BY category",
            json!([]),
        )?) {
            if let Some(count) = counts.get_mut(num(&row[0]) as usize) {
                *count = num(&row[1]);
            }
        }
        for (i, name) in CATS.iter().enumerate() {
            let value = counts[i];
            let pct = if total == 0 {
                "—".into()
            } else {
                format!("{:.1}%", 100.0 * value as f64 / total as f64)
            };
            n.push(json!([
                "meter",
                format!("{name}     {value}    ·    {pct}"),
                i,
                value,
                total.max(1)
            ]));
        }
        n.push(link(
            &format!("Missed junk reported    {}", num(&self.p["misses"])),
            "ask",
        ));
        Ok(n)
    }
    fn main_view(&mut self) -> Result {
        let page = s(&self.nav["page"]).to_string();
        let heading = if !s(&self.nav["thread"]).is_empty() {
            s(&self.nav["thread"])
        } else if page.is_empty() || page == "Inbox" {
            if flag(&self.p["primary"]) {
                "Spam Denied"
            } else {
                "Companion mode"
            }
        } else {
            &page
        };
        let header = json!([
            "header",
            heading,
            [
                ["actions", "Menu", ["menu"]],
                ["message", "New SMS", ["compose"]],
                ["settings", "Settings", ["settings"]]
            ]
        ]);
        let body = match page.as_str() {
            "Rules" => self.rules()?,
            "Stats" => self.stats()?,
            _ => self.messages()?,
        };
        let tabs = ["Inbox", "Junk", "Stats", "Rules"].map(|key| {
            json!([
                "tab",
                key,
                ["nav", key],
                page == key || (page.is_empty() && key == "Inbox")
            ])
        });
        let bottom = if num(&self.p["waiting"]) > 0 {
            line(vec![
                primary(format!("{} in review", self.p["waiting"]), json!(["queue"])),
                link("Test", "test"),
            ])
        } else if !s(&self.nav["thread"]).is_empty()
            && matches!(s(&self.nav["source"]), "SMS" | "Sent")
        {
            line(vec![
                button("Reply", json!(["compose", self.nav["thread"]])),
                button("AI agent", json!(["agent", self.nav["thread"]])),
            ])
        } else {
            line(vec![
                link("Test", "test"),
                primary("Ask about filtering", json!(["ask"])),
            ])
        };
        self.out
            .push(json!(["screen", header, body, ["row", tabs], bottom]));
        Ok(())
    }
    fn detail(&mut self, id: &V) -> Result {
        let m = self.call(json!(["row", id]))?;
        self.call(json!(["mark", id, true]))?;
        let source = s(&m[4]);
        let mut n = vec![
            json!(["category", format!("{}  ·  {}", cat(&m[2]), s(&m[5])), m[2]]),
            json!(["date", m[3], source]),
            label(s(&m[1]), 18, "select"),
            button(
                if source == "MMS" {
                    "Open messaging app"
                } else {
                    if matches!(source, "SMS" | "Sent") {
                        "Reply by SMS"
                    } else {
                        "Open conversation"
                    }
                },
                json!(["open", source, m[0]]),
            ),
            button("Correct category", json!(["correct", id])),
            line(vec![
                button("Trust", task(json!(["preview", ["Trust", m[0], 0], -1]))),
                button(
                    "Block sender",
                    task(json!(["preview", ["Sender", m[0], 4], -1])),
                ),
            ]),
            button("Suggest rule", json!(["suggest", m])),
            button("Ask about this message", json!(["ask", m])),
        ];
        if source == "MMS" || m[0] == "Carrier" {
            n.insert(3, link("MMS attachments", "media"))
        }
        let automatic = flag(&self.p["auto"]) && source != "Sent";
        if automatic {
            n.push(output());
        }
        let held = self.query(
            "SELECT subscription FROM local_sms WHERE message_id=?",
            json!([id]),
        )?;
        if !items(&held).is_empty() {
            n.push(button(
                "Copy to system SMS inbox",
                json!(["release", id, held[0][0]]),
            ));
        }
        n.push(button(
            if m[7] == 1 { "Restore" } else { "Archive" },
            json!(["archive", id, m[7] != 1]),
        ));
        n.push(button("Mark unread", json!(["mark", id])));
        self.show(s(&m[0]), n);
        if automatic {
            self.out.push(json!([
                "task",
                [
                    "runLocal",
                    m,
                    "Review this message for spam or fraud.",
                    true
                ]
            ]));
        }
        self.refresh();
        Ok(())
    }
    pub(super) fn inbox(&mut self, a: &V) -> Result {
        let key = s(&a[0]);
        match key {
            "main" => return self.main_view(),
            "menu" => self.show(
                "Workspace",
                vec![
                    button("Inbox", json!(["nav", "Inbox"])),
                    button("Junk", json!(["nav", "Junk"])),
                    button("Archive", json!(["nav", "Archive"])),
                    button("Stats", json!(["nav", "Stats"])),
                    button("Rules", json!(["nav", "Rules"])),
                    link("Data", "data"),
                    link("Models", "models"),
                    link("Diagnostics", "diagnostics"),
                    link("Setup", "setup"),
                    link("New SMS", "compose"),
                    link("Default SMS app", "smsRole"),
                    link("Delivery queue", "queue"),
                    link("Call screening & spam lists", "calls"),
                    link("MMS & attachments", "media"),
                ],
            ),
            "nav" | "back" => {
                if key == "back"
                    && matches!(s(&self.nav["page"]), "Inbox" | "")
                    && ["thread", "search", "filter"]
                        .iter()
                        .all(|k| s(&self.nav[k]).is_empty())
                {
                    self.out.push(json!(["exit"]));
                    return Ok(());
                }
                self.close(255);
                self.nav = json!({"page":if key=="back"{"Inbox"}else{s(&a[1])}});
                self.refresh();
            }
            "search" if s(&self.nav["search"]).is_empty() => self.show(
                "Search",
                vec![
                    field("q", "Sender or message", "", "text"),
                    primary("Search", json!(["searchSubmit"])),
                ],
            ),
            "page" | "thread" | "group" | "search" | "searchSubmit" | "filter" | "source" => {
                self.nav["offset"] = json!(0);
                match key {
                    "page" => self.nav["offset"] = json!(num(&a[1]).max(0)),
                    "thread" => {
                        self.nav["thread"] = a[1].clone();
                        self.nav["source"] = a[2].clone();
                    }
                    "group" => {
                        if s(&self.nav["thread"]).is_empty() {
                            self.store(json!({"group":self.p["group"]==false}))?;
                        }
                        self.nav["thread"] = json!("");
                    }
                    "search" => self.nav["search"] = json!(""),
                    "searchSubmit" => {
                        self.nav["search"] = json!(s(&self.fields["q"]).trim());
                        self.close(1);
                    }
                    "source" => {
                        self.store(json!({"source":a[1]}))?;
                        self.close(1);
                    }
                    _ => {
                        if a[1] == "Junk" && matches!(s(&self.nav["page"]), "" | "Inbox") {
                            self.nav["page"] = json!("Junk");
                        }
                        self.nav["filter"] = json!(if a[1] == "All" { "" } else { s(&a[1]) });
                        self.close(1);
                    }
                }
                self.refresh();
            }
            "filters" => {
                let mut names = vec!["All", "Unread"];
                if self.nav["page"] != "Junk" {
                    names.extend(CATS);
                }
                let mut n: Nodes = names
                    .iter()
                    .map(|name| button(name, json!(["filter", name])))
                    .collect();
                if flag(&self.p["hub"]) {
                    for src in ["Both", "SMS", "Chats"] {
                        n.push(json!([
                            "button",
                            src,
                            ["source", src],
                            self.p["source"] == src
                        ]));
                    }
                }
                self.show("Filters", n);
            }
            "view" => self.detail(&a[1])?,
            "correct" => self.show(
                "Remember similar wording",
                CATS.iter()
                    .enumerate()
                    .map(|(i, c)| button(c, json!(["learn", a[1], i])))
                    .collect(),
            ),
            "learn" => {
                let m = self.call(json!(["row", a[1]]))?;
                let rule = run(&json!({"op":"learn","message":[m[0],m[1],a[2]]}))?;
                self.call(json!(["correct", a[1], a[2], rule]))?;
                if a[2] == 4 && m[2] != 4 {
                    self.store(json!({"misses":num(&self.p["misses"])+1}))?;
                }
                self.close(2);
                self.refresh();
                self.toast("Correction saved");
            }
            "suggest" => {
                let rows = self.query(
                    "SELECT sender,body,category FROM messages ORDER BY stamp DESC LIMIT 500",
                    json!([]),
                )?;
                let r = run(&json!({"op":"suggest","message":a[1],"rows":rows}))?;
                self.act(&json!(["edit", r]))?;
            }
            "archive" | "mark" | "release" => {
                if key == "archive" {
                    self.exec(
                        "UPDATE messages SET archived=? WHERE id=?",
                        json!([u8::from(flag(&a[2])), a[1]]),
                    )?;
                } else if key == "mark" {
                    self.call(json!(["mark", a[1], false]))?;
                } else {
                    self.call(a.clone())?;
                    self.toast("Saved to system inbox");
                }
                self.close(1);
                self.refresh();
            }
            "open" if matches!(s(&a[1]), "SMS" | "Sent") => {
                self.inbox(&json!(["compose", a[2]]))?
            }
            "open" => {
                self.call(a.clone())?;
            }
            "compose" => self.show(
                "New SMS",
                vec![
                    field("to", "Phone number", s(&a[1]), "phone"),
                    link("Choose from contacts", "contacts"),
                    note(if flag(&self.p["primary"]) {
                        "Direct SMS · tap a suggestion to edit before sending"
                    } else {
                        "Companion mode · choose Spam Denied as default to send here"
                    }),
                    line(vec![
                        button("Suggest reply", task(json!(["suggest_replies"]))),
                        link("AI agent", "agent"),
                    ]),
                    if !s(&self.p["connection"]).is_empty() {
                        button(
                            format!("Suggest via {} · masked", s(&self.p["connection"])),
                            task(json!(["replyRemote", "", self.p["connection"]])),
                        )
                    } else {
                        note("Suggestions use the on-device model.")
                    },
                    output(),
                    field("body", "Message", s(&a[2]), "text"),
                    primary(
                        if flag(&self.p["primary"]) {
                            "Review SMS"
                        } else {
                            "Enable direct SMS"
                        },
                        json!(["reviewSms"]),
                    ),
                ],
            ),
            "reviewSms" => {
                let to = s(&self.fields["to"]).trim().to_owned();
                let b = s(&self.fields["body"]).to_owned();
                required(&to, "Enter a phone number")?;
                required(&b, "Enter a message")?;
                if !flag(&self.p["primary"]) {
                    self.settings(&json!(["smsRole"]))?;
                } else if !flag(&self.p["send"]) {
                    self.call(json!(["permission", "SEND_SMS", 22]))?;
                } else {
                    self.confirm(
                        &format!("Send to {to}?"),
                        &format!("{b}\n\nCarrier charges may apply."),
                        json!(["send", to, b]),
                    );
                }
            }
            "send" => {
                self.call(a.clone())?;
                self.close(1);
                self.refresh();
            }
            _ => return Err("Unknown inbox action".into()),
        }
        Ok(())
    }
}
