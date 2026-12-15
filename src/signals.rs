//! Editable message classification. The same lists drive the settings editor,
//! inbox, history previews and the standalone Rust interface.
use super::{decision, fold, json, Rule, V};
use std::collections::BTreeMap;

// These are starting values. A saved list (including an empty one) replaces it.
const LISTS: &[(&str, &str, &str)] = &[
    ("optOut", "Opt-out wording", "reply stop|reply to stop|text stop|send stop|stop to end|stop to opt out|stop to unsubscribe|unsubscribe|opt out|optout"),
    ("offers", "Sales wording", "% off|sale ends|discount|promo|coupon|shop now|exclusive offer|special offer|save $|buy one|flash sale|free estimate|free quote|new customers|limited offer|exclusive leads|buy leads|get a quote"),
    ("codes", "Access codes", "verification code|one time|security code|otp|passcode|authentication code|login code|do not share|sign in code|code is"),
    ("bank", "Banking and payments", "debited|credited|transaction|purchase of|payment of|payment received|paid|transfer of|balance is|withdrawal|deposited|charged|payment successful|receipt for|spent|card ending|bank alert|account balance|direct deposit|debit card|fraud alert|account alert|unusual activity"),
    ("service", "Appointments and updates", "appointment|reminder|delivery|shipped|tracking|delivered|order #|order is|alert:|scheduled|arriving|confirmation|package|reservation|prescription|test results|refill ready|visit summary|your visit|lab results|security alert"),
    ("fraud", "Scam phrases", "you won a|you have won a|unpaid toll|send your password|share your seed phrase|claim your prize"),
    ("links", "Links", "http:|https:|www.|.com/|.xyz|.top/|.click/|.ly/|.info/|.vip/"),
    ("urgent", "Urgency", "immediately|act now|urgent|suspended|expires today|final warning|unpaid toll|delivery failed|incorrect address|redelivery|limited time|account locked"),
    ("lure", "Reward claims", "claim your|you won|you've won|you have won|gift card|free cash|lottery|prize|guaranteed income|crypto profit|cash reward|earn $|remote job|easy money|congratulations!"),
    ("request", "Suspicious requests", "fee|verify|click|tap|pay now|update your|confirm your|reply y|send money|login|log in|refund|password|seed phrase"),
    ("identity", "Sensitive topics", "identity|bank|account|parcel|package|wallet|shipment|delivery"),
];

pub(super) fn lists() -> V {
    V::Array(
        LISTS
            .iter()
            .map(|(key, title, terms)| {
                json!({
                    "key":key, "title":title, "terms":terms.replace('|',"\n")
                })
            })
            .collect(),
    )
}

pub(super) fn words(text: &str) -> String {
    text.split(|ch: char| !ch.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

pub(super) fn whole(normalized: &str, term: &str) -> bool {
    normalized.match_indices(term).any(|(start, _)| {
        (start == 0 || normalized.as_bytes()[start - 1] == b' ')
            && (start + term.len() == normalized.len()
                || normalized.as_bytes()[start + term.len()] == b' ')
    })
}

enum Cue {
    Words(String),
    Literal(String),
}

pub(super) struct Filters {
    cues: BTreeMap<&'static str, Vec<Cue>>,
    options: V,
    attack: bool,
}

impl Filters {
    pub(super) fn new(input: &V) -> Self {
        let options = &input["filters"];
        let mut cues = BTreeMap::new();
        if options["automatic"] != false {
            for &(key, _, defaults) in LISTS {
                if options["paused"][key] == true {
                    continue;
                }
                let text = options["terms"][key]
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| defaults.replace('|', "\n"));
                let terms = text
                    .lines()
                    .map(fold)
                    .filter(|s| !s.is_empty())
                    .map(|term| {
                        if key == "links"
                            || term.contains(['%', '$', '#', ':', '!'])
                            || words(&term).is_empty()
                        {
                            Cue::Literal(term)
                        } else {
                            Cue::Words(words(&term))
                        }
                    })
                    .collect();
                cues.insert(key, terms);
            }
        }
        Self {
            cues,
            options: options.clone(),
            attack: input["attack"] == true,
        }
    }

    pub(super) fn active(&self, kind: &str) -> bool {
        let key = match kind {
            "Area" => "areas",
            "Keyword" | "Lead" => "keywords",
            "Learned" => "learning",
            _ => return true,
        };
        self.options[key] != false
    }

    pub(super) fn contains(&self, group: &str, body: &str, normalized: &str) -> bool {
        self.cues.get(group).is_some_and(|list| {
            list.iter().any(|term| match term {
                Cue::Words(term) => whole(normalized, term),
                Cue::Literal(term) => body.contains(term),
            })
        })
    }

    pub(super) fn decide(&self, rules: &[Rule], body: &str) -> V {
        let normalized = words(body);
        let has = |group: &str| self.contains(group, body, &normalized);
        let link = has("links");
        let urgent = has("urgent");
        let request = has("request");
        let lure = has("lure");
        if has("fraud")
            || (lure && (request || link || urgent))
            || (urgent && (link || request))
            || (link && request && has("identity"))
        {
            return decision(4, "Suspicious request or reward", false);
        }

        let protected = if has("codes") {
            Some((2, "Access code"))
        } else if has("bank") {
            Some((3, "Account activity"))
        } else if has("service") {
            Some((2, "Service update"))
        } else {
            None
        };
        let offer = has("offers");
        let opt_out = has("optOut");
        let keyword = rules.iter().rev().find(|r| {
            (r.kind == "Keyword" || (r.kind == "Lead" && (offer || opt_out)))
                && whole(&normalized, &r.text)
        });
        if let Some((category, why)) = protected {
            if self.options["protect"] != false {
                let reason = if keyword.is_some() {
                    format!("{why} · protected from keyword filtering")
                } else if opt_out {
                    format!("{why} · opt-out wording ignored")
                } else {
                    why.to_string()
                };
                return decision(category, &reason, false);
            }
        }
        if let Some(r) = keyword {
            let reason = match (r.kind.as_str(), offer) {
                ("Lead", true) => " + sales wording",
                ("Lead", false) => " + opt-out wording",
                _ => "",
            };
            return decision(r.cat, &format!("Keyword · {}{reason}", r.text), true);
        }
        if self.attack && (link || lure || urgent || request) {
            return decision(4, "Under attack · elevated risk", false);
        }
        if offer && opt_out {
            return decision(
                if self.options["junkOffers"] == true {
                    4
                } else {
                    1
                },
                "Sales and opt-out wording",
                false,
            );
        }
        if let Some((category, why)) = protected {
            return decision(category, why, false);
        }
        if offer {
            return decision(1, "Sales wording", false);
        }
        if opt_out {
            return decision(0, "Opt-out wording alone · no sales match", false);
        }
        decision(0, "No matching rule", false)
    }
}
