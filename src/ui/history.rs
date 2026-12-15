//! Preview and apply run the same rule replacement and the same bounded
//! batches. Only Apply commits the transaction.
use super::*;

impl Ui<'_> {
    pub(super) fn reclassify(&mut self, apply: bool, rule: &V, original: &V) -> Result<V> {
        self.call(json!(["begin"]))?;
        let result = self.batches(apply, rule, original);
        let finished = self.call(json!(["finish", apply && result.is_ok()]));
        let report = result?;
        finished?;
        Ok(report)
    }
    fn batches(&mut self, apply: bool, rule: &V, original: &V) -> Result<V> {
        if rule.is_array() {
            self.call(json!(["saveRule", rule, original]))?;
        }
        let rules = self.call(json!(["rules"]))?;
        let mut changes = 0;
        let mut offset = 0;
        let mut preview = String::new();
        loop {
            let rows=self.query("SELECT sender,body,category,stamp,source,reason,seen,archived,id,past,intent,peer \
 FROM messages LEFT JOIN decisions ON message_id=id WHERE id>? AND source!='Sent' ORDER BY id LIMIT 256",json!([offset]))?;
            if items(&rows).is_empty() {
                break;
            }
            let decisions = run(
                &json!({"op":"screen_batch","rules":rules,"filters":self.p["filters"],"attack":self.p["attack"],"rows":rows}),
            )?;
            let mut updates = vec![];
            for (m, result) in items(&rows).iter().zip(items(&decisions)) {
                let id = num(&m[8]);
                if id <= offset {
                    return Err("Inbox row order changed".into());
                }
                offset = id;
                if m[2] != result["category"] {
                    changes += 1;
                    if !apply && changes <= 8 {
                        preview.push_str(&format!(
                            "\n\n{}  ·  {} → {}\n{}",
                            s(&m[0]),
                            cat(&m[2]),
                            cat(&result["category"]),
                            s(&m[1]).chars().take(95).collect::<String>()
                        ));
                    }
                }
                if apply {
                    updates.push(json!([result["category"], result["reason"], id]));
                }
            }
            if apply {
                self.call(json!([
                    "updateRows",
                    "UPDATE messages SET category=?,reason=? WHERE id=?",
                    updates
                ]))?;
            }
        }
        Ok(json!([changes, preview]))
    }
    pub(super) fn check_local(&mut self, a: &V) -> Result<String> {
        let pair = self.call(json!(["readText", a[1], a[2]]))?;
        let m = &pair[0];
        let prior = &pair[1];
        if !m.is_array() {
            return Ok("No readable text in the latest message.".into());
        }
        let first = self.filter(json!({"op":"screen","message":m,"replied":prior}))?;
        let mut text = format!(
            "Delivery estimate · {}\n{}\nPrior reply · {}",
            s(&first["name"]),
            s(&first["reason"]),
            match prior.as_bool() {
                Some(true) => "yes",
                Some(false) => "none found",
                None => "unknown",
            }
        );
        if ["automatic", "smart", "deviceIntent"]
            .iter()
            .any(|k| self.p["filters"][k] == false)
        {
            text.push_str("\nOn-device AI review is off.");
        } else if let Ok(label) = self.call(json!(["predict", m[1], prior])) {
            let result =
                self.filter(json!({"op":"screen","message":m,"replied":prior,"intent":label}))?;
            text.push_str(&format!(
                "\n\nAICore · {}\nDecision · {}\n{}",
                s(&label),
                s(&result["name"]),
                s(&result["reason"])
            ));
        } else {
            text.push_str("\nAICore unavailable or unclear · kept the local decision.");
        }
        Ok(text)
    }
}
