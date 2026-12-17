//! A1: one typed envelope for every inbound event and the channel registry.
use serde_json::{json, Map, Value as V};

#[derive(Clone, Debug, PartialEq)]
pub enum Channel {
    Sms,
    Mms,
    Chat { package: String },
    Call,
    Internal,
}

/// What a channel can carry back to the sender.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Capability {
    pub reply: bool,
    pub media: bool,
    pub group: bool,
    pub segments: bool,
    pub max_len: usize,
}

impl Channel {
    pub fn from_source(src: &str) -> Channel {
        match src {
            "SMS" | "Sent" => Channel::Sms,
            "MMS" => Channel::Mms,
            "Call" => Channel::Call,
            "" | "Manual" | "Internal" => Channel::Internal,
            p => Channel::Chat { package: p.to_string() },
        }
    }
    pub fn source(&self) -> String {
        match self {
            Channel::Sms => "SMS".into(),
            Channel::Mms => "MMS".into(),
            Channel::Call => "Call".into(),
            Channel::Internal => "Internal".into(),
            Channel::Chat { package } => package.clone(),
        }
    }
    /// Stable short name used by flow triggers and audience lists.
    pub fn kind(&self) -> &'static str {
        match self {
            Channel::Sms => "sms",
            Channel::Mms => "mms",
            Channel::Chat { .. } => "chat",
            Channel::Call => "call",
            Channel::Internal => "internal",
        }
    }
    pub fn capability(&self) -> Capability {
        match self {
            Channel::Sms => Capability { reply: true, media: false, group: false, segments: true, max_len: 1600 },
            Channel::Mms => Capability { reply: true, media: true, group: true, segments: false, max_len: 5000 },
            Channel::Chat { .. } => Capability { reply: true, media: false, group: true, segments: false, max_len: 4000 },
            Channel::Call => Capability { reply: true, media: false, group: false, segments: true, max_len: 1600 },
            Channel::Internal => Capability { reply: false, media: false, group: false, segments: false, max_len: 0 },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EventKind {
    Message,
    Call,
    Schedule,
    Idle,
    Command,
    Manual,
    SubFlow,
    Error,
}
impl EventKind {
    pub fn parse(x: &str) -> EventKind {
        match x {
            "Call" => EventKind::Call,
            "Schedule" => EventKind::Schedule,
            "Idle" => EventKind::Idle,
            "Command" => EventKind::Command,
            "Manual" => EventKind::Manual,
            "SubFlow" => EventKind::SubFlow,
            "Error" => EventKind::Error,
            _ => EventKind::Message,
        }
    }
    pub fn name(&self) -> &'static str {
        match self {
            EventKind::Message => "Message",
            EventKind::Call => "Call",
            EventKind::Schedule => "Schedule",
            EventKind::Idle => "Idle",
            EventKind::Command => "Command",
            EventKind::Manual => "Manual",
            EventKind::SubFlow => "SubFlow",
            EventKind::Error => "Error",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub id: i64,
    pub kind: EventKind,
    pub channel: Channel,
    pub thread: i64,
    pub sender: String,
    pub name: String,
    pub members: Vec<String>,
    pub text: String,
    pub stamp: i64,
    pub subscription: i64,
    pub zone_offset: i64,
    pub category: i64,
    pub contact: bool,
    /// Unknown fields survive a round trip untouched.
    pub extra: Map<String, V>,
}

const KNOWN: [&str; 14] = ["id", "kind", "source", "thread", "sender", "name", "members", "text", "stamp", "subscription", "zone", "category", "contact", "channel"];

impl Event {
    pub fn from_json(v: &V) -> Event {
        let mut extra = Map::new();
        if let Some(o) = v.as_object() {
            for (k, x) in o {
                if !KNOWN.contains(&k.as_str()) {
                    extra.insert(k.clone(), x.clone());
                }
            }
        }
        let st = |k: &str| v[k].as_str().unwrap_or("").to_string();
        Event {
            id: v["id"].as_i64().unwrap_or(0),
            kind: EventKind::parse(v["kind"].as_str().unwrap_or("Message")),
            channel: Channel::from_source(v["source"].as_str().unwrap_or("SMS")),
            thread: v["thread"].as_i64().unwrap_or(0),
            sender: st("sender"),
            name: st("name"),
            members: v["members"].as_array().into_iter().flatten().filter_map(|m| m.as_str().map(String::from)).collect(),
            text: st("text"),
            stamp: v["stamp"].as_i64().unwrap_or(0),
            subscription: v["subscription"].as_i64().unwrap_or(-1),
            zone_offset: v["zone"].as_i64().unwrap_or(0),
            category: v["category"].as_i64().unwrap_or(0),
            contact: v["contact"] == true,
            extra,
        }
    }
    pub fn to_json(&self) -> V {
        let mut o = self.extra.clone();
        let mut put = |k: &str, x: V| {
            o.insert(k.into(), x);
        };
        put("id", json!(self.id));
        put("kind", json!(self.kind.name()));
        put("source", json!(self.channel.source()));
        put("channel", json!(self.channel.kind()));
        put("thread", json!(self.thread));
        put("sender", json!(self.sender));
        put("name", json!(self.name));
        put("members", json!(self.members));
        put("text", json!(self.text));
        put("stamp", json!(self.stamp));
        put("subscription", json!(self.subscription));
        put("zone", json!(self.zone_offset));
        put("category", json!(self.category));
        put("contact", json!(self.contact));
        V::Object(o)
    }
    /// A messages row: sender, body, category, stamp, source, reason, seen, archived, id, thread.
    pub fn from_row(r: &V) -> Event {
        Event::from_json(&json!({
            "sender": r[0], "text": r[1], "category": r[2], "stamp": r[3], "source": r[4],
            "id": r[8], "thread": r[9], "reason": r[5]
        }))
    }
    /// Conversation key the rest of the app uses: the sender for 1:1, group:<thread> for groups.
    pub fn key(&self) -> String {
        if self.members.len() > 1 && self.thread > 0 {
            format!("group:{}", self.thread)
        } else {
            self.sender.clone()
        }
    }
    pub fn first_name(&self) -> String {
        let n = if self.name.is_empty() { &self.sender } else { &self.name };
        n.split_whitespace().next().unwrap_or("").to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rows_and_envelopes_round_trip_losslessly_with_unknown_fields() {
        let v = json!({"id":7,"kind":"Message","source":"com.whatsapp","channel":"chat","thread":5,"sender":"+17025550101","name":"Alice Smith","members":["+17025550101"],"text":"hi","stamp":10,"subscription":1,"zone":-300,"category":0,"contact":true,"future":{"x":1}});
        let e = Event::from_json(&v);
        assert_eq!(e.channel, Channel::Chat { package: "com.whatsapp".into() });
        assert_eq!(e.to_json(), v);
        assert_eq!(Event::from_json(&e.to_json()), e);
        assert_eq!(e.first_name(), "Alice");
        for src in ["SMS", "MMS", "Call", "Internal", "org.telegram.messenger"] {
            let c = Channel::from_source(src);
            assert_eq!(Channel::from_source(&c.source()), c);
        }
        assert!(Channel::Sms.capability().segments && !Channel::Internal.capability().reply);
        let row = Event::from_row(&json!(["+1702", "body", 4, 99, "SMS", "why", 0, 0, 12, 3]));
        assert_eq!((row.id, row.thread, row.category, row.extra["reason"].clone()), (12, 3, 4, json!("why")));
    }
}
