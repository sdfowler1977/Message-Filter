use super::*;

pub(super) fn summary(report: &V, compare: bool) -> String {
    if report["total"] == 0 {
        return "No incoming SMS found. This test excludes MMS and RCS.".into();
    }
    let mut text = format!("Tested {} incoming SMS", report["total"]);
    let opt = &report["optOut"];
    for (i, name) in CATS.iter().enumerate() {
        text.push_str(&format!(
            "{}{name} {}",
            if i % 2 == 0 { "\n" } else { "    " },
            report["counts"][i]
        ));
    }
    text.push_str(&format!(
        "\n\nOpt-out wording {}\nNotifications or transactions {}\nJunk with opt-out wording {}",
        items(opt).iter().map(num).sum::<i64>(),
        num(&opt[2]) + num(&opt[3]),
        opt[4]
    ));
    if compare {
        text.push_str(&format!(
            "\n\nKeyword matches {} · already Junk {}",
            report["matched"], report["existingJunk"]
        ));
        if report["keywordsEnabled"] == true {
            text.push_str(&format!(
                "\nAdditional Junk with a keyword alone {}\nWith sales or opt-out wording required {}",
                report["keywordJunk"], report["leadJunk"]
            ));
        } else {
            text.push_str("\nKeyword rules are paused.");
        }
    }
    text
}
impl Ui<'_> {
    fn test_result(&mut self, v: &V) {
        self.result(vec![accent(format!(
            "Rules · {}\n{}",
            s(&v["name"]),
            s(&v["reason"])
        ))]);
    }
    pub(super) fn testscreen(&mut self, a: &V) -> Result {
        match s(&a[0]) {
            "test" => {
                let mut n = vec![
                    note("Try your current rules. Samples stay out of your inbox."),
                    line(vec![button("Check latest SMS", json!(["latest", false])), button("Check latest MMS", json!(["latest", true]))]),
                    link("Background & models", "background"),
                    link("Test recent SMS", "recent"),
                ];
                let samples = self.filter(json!({"op":"samples"}))?;
                for pair in items(&samples).chunks(2) {
                    n.push(line(pair.iter().map(|sample| button(s(&sample["title"]), json!(["sample", sample]))).collect()));
                }
                n.extend([
                    field("sender", "Sender", "", "text"),
                    field("body", "Message to test", "", "text"),
                    line(vec![link("Run rules", "classify"), primary("Check with local AI", json!(["try"]))]),
                    output(),
                    link("Ask about this sample", "testHelp"),
                ]);
                self.show("Filter test", n);
            }
            "sample" => {
                self.set("sender", a[1]["sender"].clone());
                self.set("body", a[1]["body"].clone());
                self.test_result(&a[1]["sms"]);
            }
            "classify" | "try" | "testHelp" => {
                let row = json!([s(&self.fields["sender"]).trim(), self.fields["body"]]);
                required(s(&row[1]), "Choose a sample or enter text")?;
                if a[0] == "classify" {
                    let sms = self.filter(json!({"op":"classify","message":row}))?;
                    self.test_result(&sms);
                } else if a[0] == "try" {
                    self.testscreen(&json!(["latest", false, row]))?;
                } else {
                    self.assistant(&json!(["ask", row]))?;
                }
            }
            "latest" => {
                if !a[2].is_array() && !self.read_access(false)? {
                    return Ok(());
                }
                let name = if a[2].is_array() {
                    "Sample"
                } else if flag(&a[1]) {
                    "Latest MMS text"
                } else {
                    "Latest SMS"
                };
                self.show("Local AI check", vec![note(format!("{name} · Read-only. No import, messages sent or read-status changes.")), output()]);
                self.out.push(task(json!(["readCheck", a[1], a[2]])));
            }
            "readCheck" => {
                let answer = self.check_local(a)?;
                self.result(vec![accent(answer)]);
            }
            "recent" => self.show(
                "Recent SMS",
                vec![
                    note("Rules only. Nothing gets imported or marked read."),
                    line(vec![label("Latest SMS (1–200)", 14, "ink"), field("count", "Count", "50", "digits")]),
                    field("keywords", "Optional keywords", "", "text"),
                    note("Separate phrases with commas to compare two ways to filter them without saving rules."),
                    primary("Run local test", json!(["audit"])),
                    output(),
                ],
            ),
            "audit" => {
                let limit = s(&self.fields["count"]).trim().parse::<u16>().unwrap_or(0);
                if !(1..=200).contains(&limit) {
                    return Err("Choose 1–200 messages".into());
                }
                let terms = s(&self.fields["keywords"]).trim().to_string();
                if !flag(&a[1]) {
                    if self.read_access(false)? {
                        self.out.push(task(json!(["audit", true])));
                    }
                } else {
                    let v = self.call(json!(["audit", limit, terms]))?;
                    self.result(vec![accent(summary(&v, !terms.is_empty()))]);
                }
            }
            _ => return Err("Unknown message test".into()),
        }
        Ok(())
    }
}
