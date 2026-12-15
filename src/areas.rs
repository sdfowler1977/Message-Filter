use super::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
struct Group {
    total: usize,
    senders: BTreeSet<String>,
    sales: usize,
    junk: usize,
    ordinary: usize,
}
/// Measure the non-area verdict first. Area policies must never inflate the evidence for themselves.
pub(crate) fn summarize(rows: &[V], rules: &[Rule], filters: &Filters) -> V {
    let mut counts: BTreeMap<String, Group> = BTreeMap::new();
    for row in rows {
        if row[2] == "chat"
            || row[4]
                .as_str()
                .is_some_and(|source| !matches!(source, "SMS" | "MMS"))
        {
            continue;
        }
        let sender = s(&row[0]);
        let Some(code) = area_code(sender) else {
            continue;
        };
        let n = number(sender);
        let raw = s(&row[1]);
        let verdict = content(rules, filters, &n, &fold(raw), raw);
        let group = counts.entry(code).or_default();
        group.total += 1;
        group.senders.insert(n);
        match verdict["category"].as_u64() {
            Some(1) => group.sales += 1,
            Some(4) => group.junk += 1,
            _ => group.ordinary += 1,
        }
    }
    let mut groups: Vec<_> = counts.into_iter().collect();
    groups.sort_by_key(|(_, g)| std::cmp::Reverse((g.junk + g.sales, g.total)));
    V::Array(groups.iter().map(|(code,g)|json!({"code":code,"texts":g.total,"numbers":g.senders.len(),"sales":g.sales,"junk":g.junk,"other":g.ordinary})).collect())
}
