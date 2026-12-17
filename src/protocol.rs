// Local JSON-RPC transports. No provider credentials or phone storage exposed.
use super::*;
use std::collections::HashSet;
#[derive(Default)]
pub struct Peer {
    sessions: HashSet<String>,
    serial: u64,
}
fn request(text: &str) -> Result<V, String> {
    let text = text.trim();
    let v = if text.starts_with('{') {
        serde_json::from_str(text).map_err(|e| format!("Invalid request: {e}"))?
    } else {
        json!({"op":"help","question":text})
    };
    run(&v)
}
impl Peer {
    fn id(&mut self) -> String {
        self.serial += 1;
        format!("filter-{}", self.serial)
    }
    fn result(&mut self, method: &str, p: &V) -> Result<V, String> {
        match method {
            "initialize" if p["protocolVersion"].is_number() => Ok(
                json!({"protocolVersion":1,"agentInfo":{"name":"filter","version":env!("CARGO_PKG_VERSION")},"agentCapabilities":{"loadSession":false,"promptCapabilities":{"image":false,"audio":false}}}),
            ),
            "initialize" => {
                let version = match s(&p["protocolVersion"]) {
                    "2024-11-05" | "2025-03-26" | "2025-06-18" => s(&p["protocolVersion"]),
                    _ => "2025-11-25",
                };
                Ok(
                    json!({"protocolVersion":version,"capabilities":{"tools":{"listChanged":true}},"serverInfo":{"name":"filter","version":env!("CARGO_PKG_VERSION")}}),
                )
            }
            "ping" => Ok(json!({})),
            "tools/list" => Ok(
                json!({"tools":[{"name":"draft_reply","description":"Prepare a reply prompt or validate reply options. No sending.","inputSchema":{"type":"object","required":["rows"],"properties":{"rows":{"type":"array"},"goal":{"type":"string"},"remote":{"type":"boolean"},"answer":{"type":"string"}}}},{"name":"filter","description":"Classify an SMS, check call rules, get help or preview rules on supplied messages. No phone access.","inputSchema":{"type":"object","required":["op"],"properties":{"op":{"type":"string","enum":["classify","areas","call","help","batch","preview","validate","learn","suggest","proposal","prompt"]},"number":{"type":"string"},"message":{"type":"array"},"rows":{"type":"array"},"rules":{"type":"array"},"question":{"type":"string"},"rule":{"type":"array"},"attack":{"type":"boolean"}}}},{"name":"automation","description":"Validate, simulate or inspect automation flows on supplied data: flows, templates, matchers, SMS segments, knowledge search and model proposals. Never sends.","inputSchema":{"type":"object","required":["op"],"properties":{"op":{"type":"string","enum":["flow_validate","flow_builtin","flow_simulate","template_render","segments","match_test","kb_search","proposal_validate","providers","insight"]},"flow":{"type":"object"},"event":{"type":"object"},"state":{"type":"object"},"template":{"type":"string"},"scope":{"type":"object"},"text":{"type":"string"},"match":{"type":"object"},"query":{"type":"string"},"entries":{"type":"array"},"kind":{"type":"string"},"answer":{"type":"string"}}}}]}),
            ),
            "tools/call" if p["name"] == "draft_reply" => {
                let mut req = p["arguments"].clone();
                if !req.is_object() {
                    return Err("Missing arguments".into());
                }
                req["op"] = json!("draft_reply");
                let result = run(&req)?;
                Ok(json!({"content":[{"type":"text","text":result.to_string()}]}))
            }
            "tools/call" if p["name"] == "automation" => {
                let r = engine::ops(&p["arguments"]).unwrap_or_else(|| Err("Unknown automation op".into()));
                let failed = r.is_err();
                let text = r.map(|v| v.to_string()).unwrap_or_else(|e| e);
                Ok(json!({"isError":failed,"content":[{"type":"text","text":text}]}))
            }
            "tools/call" if p["name"] == "filter" => {
                let r = run(&p["arguments"]);
                let failed = r.is_err();
                let text = r.map(|v| v.to_string()).unwrap_or_else(|e| e);
                Ok(json!({"isError":failed,"content":[{"type":"text","text":text}]}))
            }
            "session/new" => {
                let id = self.id();
                self.sessions.insert(id.clone());
                Ok(json!({"sessionId":id}))
            }
            "session/prompt" => {
                if !self.sessions.contains(s(&p["sessionId"])) {
                    return Err("Unknown session".into());
                }
                let t = p["prompt"]
                    .as_array()
                    .ok_or("Expected prompt blocks")?
                    .iter()
                    .filter_map(|b| b["text"].as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                let reply = request(&t)?;
                println!(
                    "{}",
                    json!({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":p["sessionId"],"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":reply.as_str().map(String::from).unwrap_or_else(||reply.to_string())}}}})
                );
                Ok(json!({"stopReason":"end_turn"}))
            }
            "message/send" => {
                let part = &p["message"]["parts"][0];
                let reply = if part["data"].is_object() {
                    run(&part["data"])?
                } else {
                    request(part["text"].as_str().ok_or("Expected data or text")?)?
                };
                let mut out = json!({"kind":"message","messageId":self.id(),"role":"agent","parts":[{"kind":"data","data":{"result":reply}}]});
                if p["message"]["contextId"].is_string() {
                    out["contextId"] = p["message"]["contextId"].clone()
                }
                Ok(out)
            }
            _ => Err("Method not found".into()),
        }
    }
    pub fn handle(&mut self, v: &V) -> Option<V> {
        let id = v.get("id")?;
        let mut response = json!({"id":id,"jsonrpc":"2.0"});
        match self.result(s(&v["method"]), &v["params"]) {
            Ok(result) => response["result"] = result,
            Err(message) => {
                response["error"] = json!({"code":if message=="Method not found"{-32601}else{-32602},"message":message})
            }
        }
        Some(response)
    }
}
