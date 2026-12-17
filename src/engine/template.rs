//! A4: the closed template and expression language. One parser, two entry points:
//! render() for reply text and eval() for conditions and values. Fuel-bounded, no I/O.
use super::matcher;
use serde_json::{json, Value as V};

pub const FUEL: u32 = 2000;

/// Seeded so a dry run gives the same answer twice.
pub struct Rng(pub u64);
impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub fn below(&mut self, n: u64) -> u64 {
        if n == 0 { 0 } else { self.next() % n }
    }
    pub fn unit(&mut self) -> f64 {
        (self.next() % 1_000_000) as f64 / 1_000_000.0
    }
}

pub struct Clock {
    pub year: i64,
    pub month: i64,
    pub day: i64,
    pub hour: i64,
    pub minute: i64,
    pub second: i64,
    /// 1 = Monday ... 7 = Sunday
    pub weekday: i64,
}
pub fn clock(ms: i64, zone_minutes: i64) -> Clock {
    let secs = ms.div_euclid(1000) + zone_minutes * 60;
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    Clock { year, month, day, hour: rem / 3600, minute: rem % 3600 / 60, second: rem % 60, weekday: (days + 3).rem_euclid(7) + 1 }
}
const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
pub fn format_time(c: &Clock, fmt: &str) -> String {
    let h12 = if c.hour % 12 == 0 { 12 } else { c.hour % 12 };
    let tokens: [(&str, String); 14] = [
        ("yyyy", format!("{:04}", c.year)),
        ("MMMM", MONTHS[(c.month - 1) as usize].into()),
        ("MM", format!("{:02}", c.month)),
        ("dd", format!("{:02}", c.day)),
        ("EEEE", DAYS[(c.weekday - 1) as usize].into()),
        ("EEE", DAYS[(c.weekday - 1) as usize][..3].into()),
        ("HH", format!("{:02}", c.hour)),
        ("hh", format!("{:02}", h12)),
        ("h", h12.to_string()),
        ("mm", format!("{:02}", c.minute)),
        ("ss", format!("{:02}", c.second)),
        ("a", if c.hour < 12 { "AM".into() } else { "PM".into() }),
        ("M", c.month.to_string()),
        ("d", c.day.to_string()),
    ];
    let mut out = String::new();
    let mut rest = fmt;
    'outer: while !rest.is_empty() {
        for (t, v) in &tokens {
            if rest.starts_with(t) {
                out.push_str(v);
                rest = &rest[t.len()..];
                continue 'outer;
            }
        }
        let c = rest.chars().next().unwrap();
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}

fn text_of(v: &V) -> String {
    match v {
        V::String(s) => s.clone(),
        V::Null => String::new(),
        V::Bool(b) => b.to_string(),
        V::Number(n) => {
            if let Some(f) = n.as_f64() {
                if f.fract() == 0.0 && f.abs() < 1e15 { format!("{}", f as i64) } else { n.to_string() }
            } else {
                n.to_string()
            }
        }
        other => other.to_string(),
    }
}
fn truthy(v: &V) -> bool {
    match v {
        V::Null => false,
        V::Bool(b) => *b,
        V::Number(n) => n.as_f64().unwrap_or(0.0) != 0.0,
        V::String(s) => !s.is_empty(),
        V::Array(a) => !a.is_empty(),
        V::Object(o) => !o.is_empty(),
    }
}
fn number(v: &V) -> Option<f64> {
    match v {
        V::Number(n) => n.as_f64(),
        V::String(s) => s.trim().parse().ok(),
        V::Bool(b) => Some(f64::from(u8::from(*b))),
        _ => None,
    }
}

pub struct Ctx<'a> {
    pub scope: &'a V,
    pub rng: &'a mut Rng,
    pub fuel: u32,
}
impl Ctx<'_> {
    fn burn(&mut self) -> Result<(), String> {
        if self.fuel == 0 {
            return Err("Expression is too complex (fuel exhausted)".into());
        }
        self.fuel -= 1;
        Ok(())
    }
    /// Variables and their aliases. Unknown names are an error, never sent raw.
    fn lookup(&mut self, path: &str) -> Result<V, String> {
        self.burn()?;
        let s = self.scope;
        let c = clock(s["now"].as_i64().unwrap_or(0), s["zone"].as_i64().unwrap_or(0));
        let v = match path {
            "message" => s["event"]["text"].clone(),
            "name" => json!(if s["event"]["name"].as_str().unwrap_or("").is_empty() { s["event"]["sender"].clone() } else { s["event"]["name"].clone() }),
            // No contact name means no first name, so {first_name|default:there} reads naturally.
            "first_name" => json!(text_of(&s["event"]["name"]).split_whitespace().next().map(String::from).unwrap_or_default()),
            "number" => s["event"]["sender"].clone(),
            "channel" => s["event"]["channel"].clone(),
            "time" => json!(format_time(&c, "h:mm a")),
            "date" => json!(format_time(&c, "MMMM d, yyyy")),
            "weekday" => json!(DAYS[(c.weekday - 1) as usize]),
            "hour" => json!(c.hour),
            "minute" => json!(c.minute),
            "day" => json!(c.weekday),
            "previous" => s["previous"].clone(),
            "reply_count" => s["replyCount"].clone(),
            p if p.chars().all(|ch| ch.is_ascii_digit()) => s["capture"][p.parse::<usize>().unwrap_or(0)].clone(),
            p => {
                let mut parts = p.split('.');
                let root = parts.next().unwrap_or("");
                let mut cur = match root {
                    "event" => s["event"].clone(),
                    "thread" => s["thread"].clone(),
                    "lists" => s["lists"].clone(),
                    "node" => s["node"].clone(),
                    "capture" => s["capture"].clone(),
                    "const" => s["constants"].clone(),
                    "counter" => s["counters"].clone(),
                    _ => return Err(format!("Unknown variable {{{p}}}")),
                };
                for part in parts {
                    cur = match part.parse::<usize>() {
                        Ok(i) if cur.is_array() => cur[i].clone(),
                        _ => cur[part].clone(),
                    };
                }
                if cur.is_null() && matches!(root, "event" | "const" | "node") {
                    return Err(format!("Unknown variable {{{p}}}"));
                }
                cur
            }
        };
        Ok(v)
    }
}

// ---------- expressions ----------
#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64),
    Str(String),
    Id(String),
    Op(&'static str),
}
fn lex(src: &str) -> Result<Vec<Tok>, String> {
    if src.len() > 2000 {
        return Err("Expression is too long".into());
    }
    let b: Vec<char> = src.chars().collect();
    let mut i = 0;
    let mut out = vec![];
    const OPS: [&str; 19] = ["==", "!=", "<=", ">=", "&&", "||", "<", ">", "!", "(", ")", ",", "+", "-", "*", "/", "%", "?", ":"];
    while i < b.len() {
        let c = b[i];
        if c.is_whitespace() {
            i += 1;
        } else if c.is_ascii_digit() {
            let st = i;
            while i < b.len() && (b[i].is_ascii_digit() || b[i] == '.') {
                i += 1;
            }
            out.push(Tok::Num(b[st..i].iter().collect::<String>().parse().map_err(|_| "Bad number")?));
        } else if c == '"' || c == '\'' {
            let q = c;
            i += 1;
            let mut s = String::new();
            while i < b.len() && b[i] != q {
                if b[i] == '\\' && i + 1 < b.len() {
                    i += 1;
                }
                s.push(b[i]);
                i += 1;
            }
            if i >= b.len() {
                return Err("Unclosed quote".into());
            }
            i += 1;
            out.push(Tok::Str(s));
        } else if c.is_alphabetic() || c == '_' {
            let st = i;
            while i < b.len() && (b[i].is_alphanumeric() || b[i] == '_' || b[i] == '.') {
                i += 1;
            }
            out.push(Tok::Id(b[st..i].iter().collect()));
        } else {
            let two: String = b[i..(i + 2).min(b.len())].iter().collect();
            if let Some(op) = OPS.iter().find(|o| o.len() == 2 && **o == two) {
                out.push(Tok::Op(op));
                i += 2;
            } else if let Some(op) = OPS.iter().find(|o| o.len() == 1 && o.starts_with(c)) {
                out.push(Tok::Op(op));
                i += 1;
            } else {
                return Err(format!("Unexpected '{c}' in expression"));
            }
        }
    }
    Ok(out)
}
struct Parser<'t, 'c, 's> {
    t: &'t [Tok],
    i: usize,
    cx: &'c mut Ctx<'s>,
}
impl Parser<'_, '_, '_> {
    fn peek(&self) -> Option<&Tok> {
        self.t.get(self.i)
    }
    fn eat(&mut self, op: &str) -> bool {
        if matches!(self.peek(), Some(Tok::Op(o)) if *o == op) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn word(&mut self, w: &str) -> bool {
        if matches!(self.peek(), Some(Tok::Id(x)) if x == w) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn expr(&mut self) -> Result<V, String> {
        let c = self.or()?;
        if self.eat("?") {
            let a = self.expr()?;
            if !self.eat(":") {
                return Err("Expected ':' in a ? b : c".into());
            }
            let b = self.expr()?;
            return Ok(if truthy(&c) { a } else { b });
        }
        Ok(c)
    }
    fn or(&mut self) -> Result<V, String> {
        let mut l = self.and()?;
        while self.eat("||") || self.word("or") {
            let r = self.and()?;
            l = json!(truthy(&l) || truthy(&r));
        }
        Ok(l)
    }
    fn and(&mut self) -> Result<V, String> {
        let mut l = self.not()?;
        while self.eat("&&") || self.word("and") {
            let r = self.not()?;
            l = json!(truthy(&l) && truthy(&r));
        }
        Ok(l)
    }
    fn not(&mut self) -> Result<V, String> {
        if self.eat("!") || self.word("not") {
            return Ok(json!(!truthy(&self.not()?)));
        }
        self.cmp()
    }
    fn cmp(&mut self) -> Result<V, String> {
        let l = self.add()?;
        self.cx.burn()?;
        for op in ["==", "!=", "<=", ">=", "<", ">"] {
            if self.eat(op) {
                let r = self.add()?;
                let ord = match (number(&l), number(&r)) {
                    (Some(a), Some(b)) if !(l.is_string() && r.is_string()) => a.partial_cmp(&b),
                    _ => Some(text_of(&l).to_lowercase().cmp(&text_of(&r).to_lowercase())),
                };
                let o = ord.unwrap_or(std::cmp::Ordering::Equal);
                use std::cmp::Ordering::*;
                return Ok(json!(match op {
                    "==" => o == Equal,
                    "!=" => o != Equal,
                    "<" => o == Less,
                    ">" => o == Greater,
                    "<=" => o != Greater,
                    _ => o != Less,
                }));
            }
        }
        if self.word("contains") {
            let r = self.add()?;
            return Ok(json!(matcher::fold(&text_of(&l)).contains(&matcher::fold(&text_of(&r)))));
        }
        if self.word("matches") {
            let r = self.add()?;
            return Ok(json!(matcher::compile(&text_of(&r))?.is_match(&text_of(&l))));
        }
        Ok(l)
    }
    fn add(&mut self) -> Result<V, String> {
        let mut l = self.mul()?;
        loop {
            if self.eat("+") {
                let r = self.mul()?;
                l = match (number(&l), number(&r), l.is_string() || r.is_string()) {
                    (Some(a), Some(b), false) => json!(a + b),
                    _ => json!(text_of(&l) + &text_of(&r)),
                };
            } else if self.eat("-") {
                let r = self.mul()?;
                l = json!(number(&l).unwrap_or(0.0) - number(&r).unwrap_or(0.0));
            } else {
                return Ok(l);
            }
        }
    }
    fn mul(&mut self) -> Result<V, String> {
        let mut l = self.unary()?;
        loop {
            let op = if self.eat("*") { "*" } else if self.eat("/") { "/" } else if self.eat("%") { "%" } else { return Ok(l) };
            let r = self.unary()?;
            let (a, b) = (number(&l).unwrap_or(0.0), number(&r).unwrap_or(0.0));
            if op != "*" && b == 0.0 {
                return Err("Division by zero".into());
            }
            l = json!(match op { "*" => a * b, "/" => a / b, _ => a % b });
        }
    }
    fn unary(&mut self) -> Result<V, String> {
        if self.eat("-") {
            return Ok(json!(-number(&self.unary()?).unwrap_or(0.0)));
        }
        self.primary()
    }
    fn primary(&mut self) -> Result<V, String> {
        self.cx.burn()?;
        let t = self.peek().cloned().ok_or("Expression ended early")?;
        self.i += 1;
        match t {
            Tok::Num(n) => Ok(json!(n)),
            Tok::Str(s) => Ok(json!(s)),
            Tok::Op("(") => {
                let v = self.expr()?;
                if !self.eat(")") {
                    return Err("Missing ')'".into());
                }
                Ok(v)
            }
            Tok::Id(id) if id == "true" || id == "false" => Ok(json!(id == "true")),
            Tok::Id(id) if id == "null" => Ok(V::Null),
            Tok::Id(id) => {
                if self.eat("(") {
                    let mut args = vec![];
                    if !self.eat(")") {
                        loop {
                            args.push(self.expr()?);
                            if self.eat(")") {
                                break;
                            }
                            if !self.eat(",") {
                                return Err(format!("Expected ',' in {id}()"));
                            }
                        }
                    }
                    return call(self.cx, &id, &args);
                }
                self.cx.lookup(&id)
            }
            Tok::Op(o) => Err(format!("Unexpected '{o}'")),
        }
    }
}
fn call(cx: &mut Ctx, f: &str, a: &[V]) -> Result<V, String> {
    let arg = |i: usize| a.get(i).cloned().unwrap_or(V::Null);
    let t = |i: usize| text_of(&arg(i));
    Ok(match f {
        "len" => json!(match arg(0) { V::Array(x) => x.len(), v => text_of(&v).chars().count() }),
        "lower" => json!(t(0).to_lowercase()),
        "upper" => json!(t(0).to_uppercase()),
        "trim" => json!(t(0).trim()),
        "default" => if truthy(&arg(0)) { arg(0) } else { arg(1) },
        "contains" => json!(matcher::fold(&t(0)).contains(&matcher::fold(&t(1)))),
        "matches" => json!(matcher::compile(&t(1))?.is_match(&t(0))),
        "similar" => json!(matcher::similarity(&t(0), &t(1))),
        "number" => json!(number(&arg(0)).unwrap_or(0.0)),
        "round" => json!(number(&arg(0)).unwrap_or(0.0).round()),
        "min" => json!(number(&arg(0)).unwrap_or(0.0).min(number(&arg(1)).unwrap_or(0.0))),
        "max" => json!(number(&arg(0)).unwrap_or(0.0).max(number(&arg(1)).unwrap_or(0.0))),
        "random" => {
            let (lo, hi) = (number(&arg(0)).unwrap_or(0.0) as i64, number(&arg(1)).unwrap_or(100.0) as i64);
            json!(lo + cx.rng.below((hi - lo + 1).max(1) as u64) as i64)
        }
        "pick" => {
            if a.is_empty() {
                return Err("pick() needs choices".into());
            }
            a[cx.rng.below(a.len() as u64) as usize].clone()
        }
        "words" => json!(t(0).split_whitespace().count()),
        "left" => json!(t(0).chars().take(number(&arg(1)).unwrap_or(0.0) as usize).collect::<String>()),
        "replace" => json!(t(0).replace(&t(1), &t(2))),
        _ => return Err(format!("Unknown function {f}()")),
    })
}

pub fn eval(src: &str, cx: &mut Ctx) -> Result<V, String> {
    let toks = lex(src)?;
    if toks.is_empty() {
        return Err("Empty expression".into());
    }
    let mut p = Parser { t: &toks, i: 0, cx };
    let v = p.expr()?;
    if p.i != toks.len() {
        return Err("Unexpected text after the expression".into());
    }
    Ok(v)
}
pub fn condition(src: &str, scope: &V, seed: u64) -> Result<bool, String> {
    let mut rng = Rng(seed | 1);
    let mut cx = Ctx { scope, rng: &mut rng, fuel: FUEL };
    eval(src, &mut cx).map(|v| truthy(&v))
}

fn url_encode(s: &str) -> String {
    s.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}
fn placeholder(inner: &str, cx: &mut Ctx) -> Result<String, String> {
    let inner = inner.trim();
    if let Some(e) = inner.strip_prefix('=') {
        return eval(e, cx).map(|v| text_of(&v));
    }
    if let Some(list) = inner.strip_prefix("pick:") {
        let opts: Vec<&str> = list.split(';').collect();
        return Ok(opts[cx.rng.below(opts.len() as u64) as usize].trim().to_string());
    }
    if let Some(range) = inner.strip_prefix("random:") {
        let (lo, hi) = range.split_once('-').ok_or("Use {random:1-10}")?;
        let (lo, hi): (i64, i64) = (lo.trim().parse().map_err(|_| "Bad random range")?, hi.trim().parse().map_err(|_| "Bad random range")?);
        return Ok((lo + cx.rng.below((hi - lo + 1).max(1) as u64) as i64).to_string());
    }
    for (prefix, default) in [("time:", ""), ("date:", "")] {
        if let Some(fmt) = inner.strip_prefix(prefix) {
            let _ = default;
            let c = clock(cx.scope["now"].as_i64().unwrap_or(0), cx.scope["zone"].as_i64().unwrap_or(0));
            return Ok(format_time(&c, fmt));
        }
    }
    let mut parts = inner.split('|');
    let path = parts.next().unwrap_or("").trim();
    let mut value = text_of(&cx.lookup(path)?);
    for filter in parts {
        let (name, arg) = filter.split_once(':').unwrap_or((filter, ""));
        value = match name.trim() {
            "upper" => value.to_uppercase(),
            "lower" => value.to_lowercase(),
            "trim" => value.trim().to_string(),
            "url" => url_encode(&value),
            "max" => value.chars().take(arg.trim().parse().map_err(|_| "Use |max:N")?).collect(),
            "default" => if value.is_empty() { arg.to_string() } else { value },
            "first" => value.split_whitespace().next().unwrap_or("").to_string(),
            f => return Err(format!("Unknown filter |{f}")),
        };
    }
    Ok(value)
}

/// Renders reply text. Every problem is reported; the text is never sent half-rendered.
pub fn render(src: &str, scope: &V, seed: u64) -> Result<String, String> {
    let mut rng = Rng(seed | 1);
    let mut cx = Ctx { scope, rng: &mut rng, fuel: FUEL };
    let mut out = String::new();
    let mut errors = vec![];
    let b: Vec<char> = src.chars().collect();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            '{' if b.get(i + 1) == Some(&'{') => {
                out.push('{');
                i += 2;
            }
            '}' if b.get(i + 1) == Some(&'}') => {
                out.push('}');
                i += 2;
            }
            '{' => {
                let Some(end) = b[i..].iter().position(|c| *c == '}') else {
                    errors.push("Unclosed {".to_string());
                    break;
                };
                let inner: String = b[i + 1..i + end].iter().collect();
                match placeholder(&inner, &mut cx) {
                    Ok(v) => out.push_str(&v),
                    Err(e) => errors.push(e),
                }
                i += end + 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    if errors.is_empty() { Ok(out) } else { Err(errors.join("; ")) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn scope() -> V {
        json!({"event":{"text":"Is the shop open?","sender":"+17025550101","name":"Alice Smith","channel":"sms"},
            "now": 1_797_000_000_000i64, "zone": -300, "capture":["open","x"],
            "thread":{"slots":{"order":"552"},"tags":{"angry":0.2}}, "lists":{"hours":{"mon":"9-5"}}})
    }
    #[test]
    fn templates_render_variables_filters_and_seeded_picks() {
        let s = scope();
        assert_eq!(render("Hi {first_name}, re: {message|max:8}", &s, 1).unwrap(), "Hi Alice, re: Is the s");
        assert_eq!(render("{{literal}} {number}", &s, 1).unwrap(), "{literal} +17025550101");
        assert_eq!(render("Order {thread.slots.order}, Mon {lists.hours.mon}, cap {1}", &s, 1).unwrap(), "Order 552, Mon 9-5, cap x");
        assert_eq!(render("{message|url}", &s, 1).unwrap(), "Is%20the%20shop%20open%3F");
        assert_eq!(render("{= len(message) > 5 ? 'long' : 'short'}", &s, 1).unwrap(), "long");
        let a = render("{pick:a;b;c}{random:1-9}", &s, 42).unwrap();
        assert_eq!(a, render("{pick:a;b;c}{random:1-9}", &s, 42).unwrap(), "seeded in dry run");
        let c = clock(1_797_000_000_000, -300);
        assert_eq!((c.year, c.month, c.day), (2026, 12, 11));
        assert_eq!(render("{date:yyyy-MM-dd} {weekday}", &s, 1).unwrap(), "2026-12-11 Friday");
        let err = render("Hi {nmae} {event.nope}", &s, 1).unwrap_err();
        assert!(err.contains("{nmae}") && err.contains("{event.nope}"), "{err}");
        assert!(render("{message|bogus}", &s, 1).is_err());
    }
    #[test]
    fn conditions_are_closed_and_fuel_bounded() {
        let s = scope();
        assert!(condition("message contains 'OPEN' && hour >= 0", &s, 1).unwrap());
        assert!(condition("not (channel == 'chat') and similar(message, 'is the shop open') > 0.9", &s, 1).unwrap());
        assert!(condition("message matches '^is'", &s, 1).unwrap());
        assert!(condition("thread.tags.angry < 0.5", &s, 1).unwrap());
        assert!(condition("1 / 0", &s, 1).is_err());
        assert!(condition("system('rm')", &s, 1).is_err(), "no functions outside the closed set");
        let deep = format!("{}1{}", "(".repeat(1200), ")".repeat(1200));
        assert!(condition(&deep, &s, 1).is_err(), "fuel stops runaway expressions");
        assert!(condition("1 +", &s, 1).is_err());
    }
}
