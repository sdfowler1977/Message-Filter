use super::*;
const COLUMNS: &str = "sender,body,category,stamp,source,reason,seen,archived,id";
const SOURCE: &str = "CASE WHEN source IN ('Sent','MMS') THEN 'SMS' ELSE source END";
const PAGE: i64 = 60;

fn selection(nav: &V, p: &V, named: &V) -> (String, Vec<String>) {
    let page = s(&nav["page"]);
    let search = s(&nav["search"]);
    // Search from the top level covers every folder and category, like mail apps.
    let everywhere = !search.is_empty() && matches!(page, "" | "Inbox") && s(&nav["filter"]).is_empty();
    let mut sql = if everywhere {
        " FROM messages WHERE 1".to_owned()
    } else {
        format!(" FROM messages WHERE archived={}", u8::from(page == "Archive"))
    };
    sql.push_str(" AND id NOT IN (SELECT id FROM delivery)");
    let mut args = vec![];
    match page {
        _ if everywhere => (),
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
    if !search.is_empty() {
        sql.push_str(" AND (instr(lower(sender),lower(?))>0 OR instr(lower(body),lower(?))>0 OR sender IN (SELECT value FROM json_each(?)))");
        args.extend([search.to_string(), search.to_string(), named.to_string()]);
    }
    (sql, args)
}

fn thread_source(v: &V) -> &str {
    match s(v) {
        "" | "Sent" | "MMS" => "SMS",
        other => other,
    }
}

impl Ui<'_> {
    fn names(&mut self, senders: Vec<V>) -> Result<V> {
        if senders.is_empty() {
            return Ok(json!({}));
        }
        self.call(json!(["names", senders]))
    }
    fn messages(&mut self) -> Result<Nodes> {
        if !s(&self.nav["thread"]).is_empty() {
            return self.conversation();
        }
        let f = s(&self.nav["filter"]).to_string();
        let search = s(&self.nav["search"]).to_string();
        let group = self.p["group"] != false;
        let mut chips = vec![if f.is_empty() {
            link("Filters", "filters")
        } else {
            primary(&f, json!(["filters"]))
        }];
        if !search.is_empty() {
            chips.push(primary(format!("Clear \u{201c}{search}\u{201d}"), json!(["search"])));
        }
        let mut n = vec![line(chips)];
        let named = if search.is_empty() {
            json!([])
        } else {
            self.call(json!(["contactSearch", search]))?
        };
        let (sql, params) = selection(&self.nav, &self.p, &named);
        let by = if group {
            format!(" GROUP BY sender,{SOURCE}")
        } else {
            String::new()
        };
        let total = num(&self.query(
            &format!("SELECT count(*) FROM (SELECT 1{sql}{by})"),
            json!(params),
        )?[0][0]);
        let limit = num(&self.nav["limit"]).max(PAGE);
        let (extra, order) = if group {
            (
                "count(*),max(printf('%020d:%020d',stamp,id))",
                "max(printf('%020d:%020d',stamp,id)) DESC",
            )
        } else {
            ("1", "stamp DESC,id DESC")
        };
        let rows = self.query(
            &format!("SELECT {COLUMNS},{extra}{sql}{by} ORDER BY {order} LIMIT {limit}"),
            json!(params),
        )?;
        if total == 0 {
            let access = flag(&self.p["receive"]);
            let title = if !access {
                "Incoming SMS is off"
            } else if !search.is_empty() {
                "No matches"
            } else if self.nav["page"] == "Junk" {
                "No junk here"
            } else {
                "No matching messages"
            };
            let hint = if access {
                "Try another filter or import previous texts."
            } else {
                "Allow SMS access to see your conversations."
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
        let senders = items(&rows).iter().map(|m| m[0].clone()).collect();
        let names = self.names(senders)?;
        for m in items(&rows) {
            let copies = num(&m[9]);
            let source = s(&m[4]);
            let from = s(&m[0]);
            let who = names[from].as_str().filter(|x| !x.is_empty()).unwrap_or(from);
            let heading = format!(
                "{}{}{}",
                if m[6] == 0 { "\u{2022}  " } else { "" },
                who,
                if copies > 1 {
                    format!("  ({copies})")
                } else {
                    String::new()
                }
            );
            let act = if group {
                json!(["thread", from, thread_source(&m[4])])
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
        if total > limit {
            n.push(json!(["more", ["more"], "bottom"]));
        }
        Ok(n)
    }
    fn conversation(&mut self) -> Result<Nodes> {
        let who = s(&self.nav["thread"]).to_string();
        let src = thread_source(&self.nav["source"]).to_string();
        let found = s(&self.nav["threadSearch"]).to_owned();
        let base = format!(
            " FROM messages WHERE sender=? AND ({SOURCE})=? AND instr(lower(body),lower(?))>0 AND id NOT IN (SELECT id FROM delivery)"
        );
        let total = num(&self.query(&format!("SELECT count(*){base}"), json!([who, src, found]))?[0][0]);
        let limit = num(&self.nav["threadLimit"]).max(PAGE);
        let mut rows = items(&self.query(
            &format!("SELECT {COLUMNS}{base} ORDER BY stamp DESC,id DESC LIMIT {limit}"),
            json!([who, src, found]),
        )?)
        .to_vec();
        rows.reverse();
        let mut n = vec![];
        if !found.is_empty() {
            n.push(line(vec![primary(format!("Clear \u{201c}{found}\u{201d} · {total} found"), json!(["search"]))]));
        }
        if total > limit {
            n.push(json!(["more", ["more"], "top"]));
        }
        let last_out = rows.iter().rposition(|m| m[4] == "Sent");
        for (i, m) in rows.iter().enumerate() {
            let out = m[4] == "Sent";
            let status = if out {
                match s(&m[5]) {
                    "Sending" => "Sending…",
                    "Send failed" => "Not sent",
                    _ if Some(i) == last_out => "Sent",
                    _ => "",
                }
            } else if m[2] == 4 {
                "Junk"
            } else {
                ""
            };
            let chosen = self.nav["selected"] == m[8];
            n.push(json!(["bubble", m[1], m[3], out, m[2], ["select", m[8]], status, chosen]));
        }
        if rows.is_empty() {
            n.push(note("No messages in this conversation yet"));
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
        let thread = s(&self.nav["thread"]).to_string();
        let heading = if !thread.is_empty() {
            let names = self.names(vec![json!(thread)])?;
            names[&thread].as_str().filter(|x| !x.is_empty()).unwrap_or(&thread).to_string()
        } else if page.is_empty() || page == "Inbox" {
            "Messages".to_string()
        } else {
            page.clone()
        };
        let selected = self.nav["selected"].clone();
        let header = if !thread.is_empty() && !selected.is_null() && selected != "" {
            json!([
                "header",
                "1 selected",
                [
                    ["back", "Clear selection", ["select", ""]],
                    ["copy", "Copy", ["copyMessage", selected]],
                    ["speak", "Read aloud", ["speak", selected]],
                    ["info", "Details", ["view", selected]]
                ]
            ])
        } else if !thread.is_empty() || !matches!(page.as_str(), "" | "Inbox" | "Junk") {
            if thread.is_empty() {
                json!(["header", heading, [["back", "Back", ["back"]], ["search", format!("Search {heading}"), ["search"]], ["actions", "Settings", ["settings"]]]])
            } else {
                json!(["header", heading, [["back", "Back", ["back"]], ["search", "Search this conversation", ["search"]], ["actions", "Conversation settings", ["settings"]]]])
            }
        } else {
            json!(["header", heading, [["actions", "Settings", ["settings"]], ["search", "Search", ["search"]]]])
        };
        let body = match page.as_str() {
            "Rules" => self.rules()?,
            "Stats" => self.stats()?,
            _ => self.messages()?,
        };
        let tabs = ["Inbox", "Junk"].map(|key| {
            json!([
                "tab",
                key,
                ["nav", key],
                page == key || (page.is_empty() && key == "Inbox")
            ])
        });
        let sms_thread = !thread.is_empty() && thread_source(&self.nav["source"]) == "SMS";
        let bottom = if sms_thread {
            let cfg = self.call(json!(["agentRead", thread]))?;
            let on = cfg[0] != "OFF";
            let status = if on { self.call(json!(["aiStatus", thread]))? } else { json!("") };
            let actions = if on {
                line(vec![
                    note(if s(&status).is_empty() { "AI is on".to_owned() } else { format!("AI  ·  {}", s(&status)) }),
                    button(if s(&status).contains("Failed") { "Retry" } else { "Reply now" }, json!(["replyNow", thread])),
                ])
            } else {
                line(vec![button("Suggest replies", task(json!(["suggest_replies", thread])))])
            };
            json!([
                "stack",
                [
                    output(),
                    actions,
                    ["composer", "body", "Text message", ["quickSend", thread], ["listen"]]
                ]
            ])
        } else if num(&self.p["waiting"]) > 0 {
            line(vec![
                primary(format!("{} in review", self.p["waiting"]), json!(["queue"])),
                link("Test", "test"),
            ])
        } else {
            line(vec![primary("Start chat", json!(["compose"]))])
        };
        let tabs = if thread.is_empty() && matches!(page.as_str(), "" | "Inbox" | "Junk") { json!(["row", tabs]) } else { json!(["row", []]) };
        self.out
            .push(json!(["screen", header, body, tabs, bottom]));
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
            note("Allow or block this sender from the conversation's menu."),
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
            "back" => {
                self.close(255);
                if !self.nav["selected"].is_null() && self.nav["selected"] != "" {
                    self.nav["selected"] = json!("");
                } else if !s(&self.nav["thread"]).is_empty() {
                    self.nav["thread"] = json!("");
                    self.nav["source"] = json!("");
                } else if !s(&self.nav["search"]).is_empty() {
                    self.nav["search"] = json!("");
                    self.nav["limit"] = json!(0);
                } else if !s(&self.nav["filter"]).is_empty() {
                    self.nav["filter"] = json!("");
                    self.nav["limit"] = json!(0);
                } else if !matches!(s(&self.nav["page"]), "Inbox" | "") {
                    self.nav = json!({"page":"Inbox"});
                } else {
                    self.out.push(json!(["exit"]));
                    return Ok(());
                }
                self.refresh();
            }
            "nav" => {
                self.close(255);
                self.nav = json!({"page":s(&a[1])});
                self.refresh();
            }
            "search" if !s(&self.nav["thread"]).is_empty() && s(&self.nav["threadSearch"]).is_empty() => self.show(
                "Search",
                vec![
                    field("q", "Search this conversation", "", "text"),
                    primary("Search", json!(["threadSearch"])),
                ],
            ),
            "search" if !s(&self.nav["thread"]).is_empty() => {
                self.nav["threadSearch"] = json!("");
                self.refresh();
            }
            "threadSearch" => {
                self.nav["threadSearch"] = json!(s(&self.fields["q"]).trim());
                self.nav["threadLimit"] = json!(0);
                self.close(1);
                self.refresh();
            }
            "search" if s(&self.nav["search"]).is_empty() => {
                let page = s(&self.nav["page"]);
                let filter = s(&self.nav["filter"]);
                let hint = if !filter.is_empty() {
                    format!("Search {filter}")
                } else if matches!(page, "Junk" | "Archive") {
                    format!("Search {page}")
                } else {
                    "Search all messages".to_owned()
                };
                self.show(
                    "Search",
                    vec![
                        field("q", &hint, "", "text"),
                        note(if hint == "Search all messages" {
                            "Covers every folder and category, including Junk and Archive."
                        } else {
                            "Covers only this folder. Search from the main list to cover everything."
                        }),
                        primary("Search", json!(["searchSubmit"])),
                    ],
                );
            }
            "page" | "thread" | "group" | "search" | "searchSubmit" | "filter" | "source" | "more" => {
                match key {
                    "page" => (),
                    "more" => {
                        let k = if s(&self.nav["thread"]).is_empty() { "limit" } else { "threadLimit" };
                        self.nav[k] = json!(num(&self.nav[k]).max(PAGE) + PAGE);
                    }
                    "thread" => {
                        self.nav["threadSearch"] = json!("");
                        self.nav["selected"] = json!("");
                        self.nav["thread"] = a[1].clone();
                        self.nav["source"] = a[2].clone();
                        self.nav["threadLimit"] = json!(0);
                    }
                    "group" => {
                        self.nav["limit"] = json!(0);
                        self.close(1);
                        if s(&self.nav["thread"]).is_empty() {
                            self.store(json!({"group":self.p["group"]==false}))?;
                        }
                        self.nav["thread"] = json!("");
                    }
                    "search" => {
                        self.nav["search"] = json!("");
                        self.nav["limit"] = json!(0);
                    }
                    "searchSubmit" => {
                        self.nav["limit"] = json!(0);
                        self.nav["search"] = json!(s(&self.fields["q"]).trim());
                        self.close(1);
                    }
                    "source" => {
                        self.store(json!({"source":a[1]}))?;
                        self.close(1);
                    }
                    _ => {
                        self.nav["limit"] = json!(0);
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
                n.push(button(
                    if self.p["group"] != false { "Show individual messages" } else { "Show conversations" },
                    json!(["group"]),
                ));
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
                    field("to", "Name or phone number", s(&a[1]), "text"),
                    line(vec![
                        primary("Find contact", json!(["findContact"])),
                        button("Open conversation", json!(["openTo"])),
                    ]),
                    link("Choose from contacts", "contacts"),
                    note("Tap a suggestion to edit it before sending"),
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
                        "Review SMS",
                        json!(["reviewSms"]),
                    ),
                ],
            ),
            "reviewSms" => {
                let to = s(&self.fields["to"]).trim().to_owned();
                let b = s(&self.fields["body"]).to_owned();
                required(&to, "Enter a phone number")?;
                required(&b, "Enter a message")?;
                if !flag(&self.p["send"]) {
                    self.call(json!(["permission", "SEND_SMS", 22]))?;
                } else {
                    self.confirm(
                        &format!("Send to {to}?"),
                        &format!("{b}\n\nCarrier charges may apply."),
                        json!(["send", to, b]),
                    );
                }
            }
            "findContact" => {
                let q = s(&self.fields["to"]).trim().to_owned();
                required(&q, "Type a name or number")?;
                let found = self.call(json!(["contactSearch", q]))?;
                let numbers: Vec<V> = items(&found).to_vec();
                let names = self.names(numbers.clone())?;
                let mut n: Nodes = numbers
                    .iter()
                    .map(|k| {
                        let name = s(&names[s(k)]);
                        button(if name.is_empty() { s(k).to_owned() } else { format!("{name} · {}", s(k)) }, json!(["openTo", k]))
                    })
                    .collect();
                if n.is_empty() {
                    n.push(note("No contact matches. Type a full number and tap Open conversation."));
                }
                self.show("Contacts", n);
            }
            "openTo" => {
                let raw = if items(a).len() > 1 { s(&a[1]).to_owned() } else { s(&self.fields["to"]).trim().to_owned() };
                required(&raw, "Type a name or number")?;
                if !raw.chars().any(|c| c.is_ascii_digit()) {
                    return self.inbox(&json!(["findContact"]));
                }
                self.close(255);
                self.nav["search"] = json!("");
                self.inbox(&json!(["thread", crate::phone::addr(&raw), "SMS"]))?;
            }
            "select" => {
                self.nav["selected"] = if self.nav["selected"] == a[1] { json!("") } else { a[1].clone() };
                self.refresh();
            }
            "copyMessage" | "speak" => {
                let m = self.call(json!(["row", a[1]]))?;
                self.call(json!([if key == "speak" { "speak" } else { "copy" }, m[1]]))?;
                if key == "copyMessage" {
                    self.toast("Copied");
                }
                self.nav["selected"] = json!("");
                self.refresh();
            }
            "listen" => {
                self.call(json!(["listen"]))?;
            }
            "replyNow" => {
                let done = self.call(json!(["replyNow", a[1]]))?;
                if done["queued"] == true {
                    self.toast("Writing a reply now");
                } else {
                    self.toast(&format!("Nothing to answer: {}", s(&done["reason"])));
                }
                self.refresh();
            }
            "quickSend" => {
                let to = s(&a[1]).to_owned();
                let b = s(&self.fields["body"]).trim().to_owned();
                required(&b, "Type a message")?;
                if !flag(&self.p["send"]) {
                    self.call(json!(["permission", "SEND_SMS", 22]))?;
                    return Ok(());
                }
                self.call(json!(["send", to, b]))?;
                self.out.push(json!(["toEnd"]));
                self.refresh();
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
