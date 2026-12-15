use super::*;

const TYPES: [&str; 6] = ["Trust", "Sender", "Phrase", "Pattern", "Keyword", "Lead"];
const AREAS: [&str; 3] = ["Allow", "Sales risk", "Block"];
fn rule_row(text: String, act: V, id: &V, active: bool) -> V {
    json!(["rule", text, act, active, ["enable", id]])
}

impl Ui<'_> {
    pub(super) fn rules(&mut self) -> Result<Nodes> {
        let rows = self.query(
            "SELECT kind,value,category,id,enabled FROM rules WHERE kind NOT IN ('Area','Calls','PresetArchive') ORDER BY id DESC",
            json!([]),
        )?;
        let mut n = vec![
            line(vec![
                primary("Add keyword", json!(["edit", ["Keyword", "", 4]])),
                link("Area codes", "areas"),
            ]),
            line(vec![
                button("Other rule", json!(["edit", ["Phrase", "", 4]])),
                link("Filter settings", "filterSettings"),
            ]),
            link("Smart filtering", "smart"),
        ];
        if self.p["filters"]["keywords"] == false {
            n.push(accent("Keywords are paused in Filter settings."));
        }
        if items(&rows).is_empty() {
            n.push(label("No personal rules yet", 19, "ink"));
            n.push(note("Use a keyword for unwanted offers. Require sales or opt-out wording for broad topics. Trust a sender under Other rule."));
        }
        for r in items(&rows) {
            let kind = if r[0] == "Lead" {
                "Sales keyword"
            } else {
                s(&r[0])
            };
            n.push(rule_row(
                format!("{}\n{kind}   ·   {}", s(&r[1]), cat(&r[2])),
                json!(["edit", r]),
                &r[3],
                r[4] == 1,
            ));
        }
        n.push(button(
            "Preview and reclassify history",
            task(json!(["preview", null, -1])),
        ));
        Ok(n)
    }
    fn area_panel(&mut self) -> Result {
        let rows = self.query(
            "SELECT value,category,id,enabled FROM rules WHERE kind='Area' ORDER BY value",
            json!([]),
        )?;
        let mut n = vec![
            self.option("areas", "Use area rules for SMS and MMS", true),
            note("Allow keeps content filtering. Sales risk moves unmatched texts to Promotion. Block sends texts to Junk. Trusted senders are exempt."),
            primary("Add area code", json!(["area", ""])),
        ];
        if items(&rows).is_empty() {
            n.push(accent("No area codes configured"));
        }
        for r in items(&rows) {
            let mode = match num(&r[1]) {
                4 => 2,
                1 => 1,
                _ => 0,
            };
            n.push(rule_row(
                format!("{}   ·   {}", s(&r[0]), AREAS[mode]),
                json!(["area", r[0]]),
                &r[2],
                r[3] == 1,
            ));
        }
        n.push(button("Review area history", task(json!(["historyAreas"]))));
        n.push(link("Test a message", "test"));
        self.show("Area codes", n);
        Ok(())
    }
    fn filter_options(&mut self) -> Result {
        let mut n = vec![
            self.option("keywords", "Use my keywords", true),
            self.option("areas", "Use area rules for SMS and MMS", true),
            self.option("learning", "Use learned corrections", true),
            accent("Automatic filtering"),
            self.option("automatic", "Use built-in message checks", true),
            self.option("protect", "Protect codes, payments and reminders", true),
            self.option("recruiting", "Use recruiting and interview cues", true),
            link("Smart filtering", "smart"),
            self.option("junkOffers", "Send sales with opt-out wording to Junk", false),
            note("Opt-out wording alone keeps the normal result. Sales combined with opt-out wording go to Promotion unless you enable Junk. Explicit rules still apply."),
            accent("Edit detection lists"),
            note("Edit or pause a list. Pausing built-in checks also pauses alert protection."),
        ];
        for entry in items(&run(&json!({"op":"filter_lists"}))?) {
            let paused = flag(&self.p["filters"]["paused"][s(&entry["key"])]);
            n.push(button(
                format!(
                    "{}{}",
                    s(&entry["title"]),
                    if paused { "   ·   Paused" } else { "" }
                ),
                json!(["list", entry]),
            ));
        }
        n.push(button(
            "Preview history",
            task(json!(["preview", null, -1])),
        ));
        self.show("Filter settings", n);
        Ok(())
    }
    fn editor(&mut self, r: &V) {
        let keyword = matches!(s(&r[0]), "Keyword" | "Lead");
        let mut n = vec![];
        if keyword {
            n.push(note(
                "Match whole words, ignoring capitalization and punctuation.",
            ));
        } else {
            n.push(choose(
                "kind",
                &TYPES,
                TYPES.iter().position(|x| *x == r[0]).unwrap_or(2),
            ));
        }
        n.push(field(
            "value",
            if keyword {
                "Word or phrase"
            } else {
                "Sender, phrase or regex"
            },
            s(&r[1]),
            "text",
        ));
        if keyword {
            n.push(check(
                "lead",
                "Require sales or opt-out wording",
                r[0] == "Lead",
                V::Null,
            ));
        }
        n.push(accent("Send matching texts to"));
        n.push(choose("category", &CATS, num(&r[2]) as usize));
        if keyword {
            n.push(note("For broad terms, require a sales cue or opt-out line. A standalone STOP rule can hide bank alerts."));
            if self.p["filters"]["keywords"] == false {
                n.push(accent("All keywords are currently paused."));
            }
        } else {
            n.push(note("Trust always selects General. Patterns ignore capitalization. Sender rules take priority over text rules."));
        }
        n.push(primary(
            "Preview matches",
            json!(["propose", keyword, r[3].as_i64().unwrap_or(-1)]),
        ));
        if num(&r[3]) > 0 {
            n.push(button("Remove this rule", json!(["remove", r])));
        }
        self.show(if keyword { "Keyword" } else { "Rule" }, n);
    }
    pub(super) fn policy(&mut self, a: &V) -> Result {
        match s(&a[0]) {
            "areas" => self.area_panel()?,
            "historyAreas" => {
                let rows = self.query("SELECT sender,body FROM messages WHERE source IN ('SMS','MMS') ORDER BY stamp DESC LIMIT 1500", json!([]))?;
                let report = self.filter(json!({"op":"areas","rows":rows}))?;
                let mut n = vec![note(format!(
                    "Last {} texts · sorted by junk and sales before applying area rules.",
                    items(&rows).len()
                ))];
                if items(&report).is_empty() {
                    n.push(accent("No eligible phone numbers in the inbox yet."));
                }
                for r in items(&report) {
                    n.push(button(
                        format!(
                            "{}  ·  {} texts from {} numbers\n{} junk   {} sales   {} other",
                            s(&r["code"]),
                            r["texts"],
                            r["numbers"],
                            r["junk"],
                            r["sales"],
                            r["other"]
                        ),
                        json!(["area", r["code"], true]),
                    ));
                }
                self.show("Area history", n);
            }
            "area" => {
                if flag(&a[2]) {
                    self.close(1);
                }
                let code = s(&a[1]);
                let row = self.query(
                    "SELECT category,id FROM rules WHERE kind='Area' AND value=?",
                    json!([code]),
                )?;
                let existing = !items(&row).is_empty();
                let mut n = vec![
                    field(
                        "code",
                        "Three-digit area code",
                        code,
                        if existing { "locked" } else { "digits" },
                    ),
                    json!([
                        "segments",
                        "area",
                        AREAS,
                        match num(&row[0][0]) {
                            4 => 2,
                            1 => 1,
                            _ => 0,
                        }
                    ]),
                    primary("Save and enable", json!(["areaSave", existing])),
                    link("Preview changes", "areaPreview"),
                ];
                if existing {
                    n.push(button(
                        format!("Remove {code}"),
                        json!(["remove", ["Area", code]]),
                    ));
                }
                self.show("Area rule", n);
            }
            "areaSave" | "areaPreview" => {
                let digits = s(&self.fields["code"]).trim().to_string();
                let r = json!([
                    "Area",
                    digits,
                    match num(&self.fields["area"]) {
                        2 => 4,
                        1 => 1,
                        _ => 0,
                    }
                ]);
                run(&json!({"op":"validate","rule":r}))?;
                if a[0] == "areaPreview" {
                    self.out.push(task(json!(["preview", r, -1, true])));
                } else {
                    if !flag(&a[1])
                        && !items(&self.query(
                            "SELECT 1 FROM rules WHERE kind='Area' AND value=?",
                            json!([digits]),
                        )?)
                        .is_empty()
                    {
                        return Err("That area is already listed. Tap it to edit.".into());
                    }
                    self.call(json!(["saveRule", r, -1]))?;
                    self.close(2);
                    self.area_panel()?;
                    self.toast(if self.p["filters"]["areas"] == false {
                        "Saved · area rules are paused"
                    } else {
                        "Saved for new texts"
                    });
                }
            }
            "remove" => self.confirm(
                "Remove rule",
                &format!(
                    "{}\nExisting messages stay in place until reclassified.",
                    s(&a[1][1])
                ),
                json!(["delete", a[1]]),
            ),
            "delete" => {
                if a[1][0] == "Area" {
                    self.exec(
                        "DELETE FROM rules WHERE kind='Area' AND value=?",
                        json!([a[1][1]]),
                    )?;
                    self.close(2);
                    self.area_panel()?;
                } else {
                    self.exec("DELETE FROM rules WHERE id=?", json!([a[1][3]]))?;
                    self.close(1);
                    self.refresh();
                }
            }
            "enable" => {
                self.exec(
                    "UPDATE rules SET enabled=? WHERE id=?",
                    json!([u8::from(flag(&self.fields["_checked"])), a[1]]),
                )?;
                self.refresh();
            }
            "filterSettings" => self.filter_options()?,
            "list" => {
                let group = &a[1];
                let id = s(&group["key"]);
                let opt = &self.p["filters"];
                self.show(
                    s(&group["title"]),
                    vec![
                        check("active", "Use this list", !flag(&opt["paused"][id]), V::Null),
                        note("One term per line. An empty list matches nothing. Saving affects new messages."),
                        field("terms", "One term per line", opt["terms"][id].as_str().unwrap_or(s(&group["terms"])), "lines"),
                        primary("Save list", json!(["terms", id])),
                        button("Load original terms", json!(["set", "terms", group["terms"]])),
                    ],
                );
            }
            "terms" => {
                let id = s(&a[1]);
                let mut f = self.p["filters"].clone();
                f["terms"][id] = json!(s(&self.fields["terms"]).trim());
                f["paused"][id] = json!(!flag(&self.fields["active"]));
                self.store(json!({"filters":f}))?;
                self.close(2);
                self.filter_options()?;
            }
            "edit" => self.editor(&a[1]),
            "propose" => {
                let kind = if flag(&a[1]) {
                    if flag(&self.fields["lead"]) {
                        "Lead"
                    } else {
                        "Keyword"
                    }
                } else {
                    TYPES
                        .get(num(&self.fields["kind"]) as usize)
                        .copied()
                        .unwrap_or("Phrase")
                };
                let r = json!([
                    kind,
                    s(&self.fields["value"]).trim(),
                    if kind == "Trust" {
                        0
                    } else {
                        num(&self.fields["category"])
                    }
                ]);
                run(&json!({"op":"validate","rule":r}))?;
                self.close(1);
                self.out.push(task(json!(["preview", r, a[2]])));
            }
            "preview" => {
                let r = &a[1];
                let result = self.reclassify(false, r, &a[2])?;
                let mut n = vec![];
                if r.is_array() {
                    n.push(accent(format!(
                        "{}  →  {}\n{}",
                        s(&r[0]),
                        cat(&r[2]),
                        s(&r[1])
                    )));
                }
                n.push(label(
                    format!("Reapplying rules would move {} messages across categories, including archived items.{}", result[0], s(&result[1])),
                    15,
                    "ink",
                ));
                if !flag(&a[3]) {
                    if r.is_array() {
                        n.push(button("Save for future messages", json!(["save", r, a[2]])));
                    }
                    n.push(primary(
                        if r.is_array() {
                            "Save and reclassify"
                        } else {
                            "Reclassify history"
                        },
                        task(json!(["bulk", r, a[2]])),
                    ));
                }
                self.show(
                    if flag(&a[3]) {
                        "Area preview"
                    } else {
                        "Review changes"
                    },
                    n,
                );
            }
            "save" => {
                self.call(json!(["saveRule", a[1], a[2]]))?;
                self.close(1);
                self.refresh();
            }
            "bulk" => {
                let r = self.reclassify(true, &a[1], &a[2])?;
                self.close(1);
                self.refresh();
                self.toast(&format!("{} category changes", r[0]));
            }
            _ => return Err("Unknown rule action".into()),
        }
        Ok(())
    }
}
