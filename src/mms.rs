//! WSP length-delimited multipart M-Retrieve.conf. No SMIL execution or remote fetches.
use super::*;
fn uint(b: &[u8], pos: &mut usize) -> Option<usize> {
    let mut n = 0usize;
    for _ in 0..5 {
        let byte = *b.get(*pos)?;
        *pos += 1;
        n = n.checked_mul(128)?.checked_add((byte & 127) as usize)?;
        if byte < 128 {
            return Some(n);
        }
    }
    None
}
fn media(b: &[u8], p: &mut usize) -> Option<String> {
    let len = match *b.get(*p)? {
        0..=30 => {
            *p += 1;
            Some(b[*p - 1] as usize)
        }
        31 => {
            *p += 1;
            Some(uint(b, p)?)
        }
        _ => None,
    };
    let start = *p;
    let mime = match *b.get(start)? {
        code if code >= 128 => {
            *p += 1;
            match code & 127 {
                3 => "text/plain",
                7 => "text/x-vcard",
                0x1d => "image/gif",
                0x1e => "image/jpeg",
                0x20 => "image/png",
                0x23 | 0x33 => "multipart",
                _ => "unknown",
            }
            .to_string()
        }
        _ => {
            let end = start + b[start..].iter().position(|x| *x == 0)?;
            *p = end + 1;
            std::str::from_utf8(&b[start..end])
                .ok()?
                .to_ascii_lowercase()
        }
    };
    if let Some(n) = len {
        let end = start.checked_add(n)?;
        if end < *p || end > b.len() {
            return None;
        }
        *p = end
    }
    Some(mime)
}
fn multipart(b: &[u8], mut p: usize) -> Option<V> {
    let mime = media(b, &mut p)?;
    if !matches!(
        mime.as_str(),
        "multipart"
            | "application/vnd.wap.multipart.related"
            | "application/vnd.wap.multipart.mixed"
            | "multipart/related"
            | "multipart/mixed"
    ) {
        return None;
    }
    let count = uint(b, &mut p)?;
    if !(1..=128).contains(&count) {
        return None;
    }
    let mut parts = vec![];
    for _ in 0..count {
        let h = uint(b, &mut p)?;
        let n = uint(b, &mut p)?;
        let start = p.checked_add(h)?;
        let end = start.checked_add(n)?;
        let hdr = b.get(p..start)?;
        let mut hp = 0usize;
        let m = media(hdr, &mut hp)?;
        let mut fname = String::new();
        // Extract Content-Location (0x8e) filename if present in part headers
        if let Some(loc_pos) = hdr[hp..].iter().position(|&x| x == 0x8e) {
            let rest = &hdr[hp + loc_pos + 1..];
            let end_n = rest.iter().position(|&x| x == 0).unwrap_or(rest.len());
            fname = String::from_utf8_lossy(&rest[..end_n]).to_string();
        }
        let bytes = b.get(start..end)?;
        if m == "text/plain" {
            parts.push(json!([
                m,
                start,
                n,
                String::from_utf8_lossy(&bytes[..n.min(20000)]),
                fname
            ]));
        } else if m != "application/smil" && m.contains('/') {
            parts.push(json!([m, start, n, "", fname]));
        }
        p = end;
    }
    (p == b.len() && !parts.is_empty()).then(|| json!(parts))
}
fn parse_from(b: &[u8]) -> Option<String> {
    for i in 2..b.len().min(4096) {
        if b[i] == 0x89 && i + 2 < b.len() {
            let vlen = b[i + 1] as usize;
            if vlen >= 2 && b[i + 2] == 0x80 && i + 2 + vlen <= b.len() {
                let raw = &b[i + 3..i + 2 + vlen];
                let end = raw.iter().position(|&x| x == 0).unwrap_or(raw.len());
                if let Ok(s) = std::str::from_utf8(&raw[..end]) {
                    let clean = s.split("/TYPE=").next().unwrap_or(s).trim();
                    if !clean.is_empty() {
                        return Some(clean.to_string());
                    }
                }
            }
        }
    }
    None
}
// Every address carried by a header field (To 0x97, Cc 0x82), "/TYPE=PLMN" stripped.
fn parse_addrs(b: &[u8], field: u8) -> Vec<String> {
    let mut out = vec![];
    // Headers end at Content-Type (0x84); never scan into the multipart/body bytes, where a
    // stray 0x97/0x82 could look like a recipient. (Byte 1 is the message type, so start at 2.)
    let limit = b.iter().enumerate().skip(2).find(|(_, &x)| x == 0x84).map(|(i, _)| i).unwrap_or(b.len()).min(8192);
    let mut i = 2;
    while i + 1 < limit {
        if b[i] == field {
            let mut p = i + 1;
            let (start, end);
            if b[p] < 32 && p + 1 < b.len() {
                let vlen = b[p] as usize;
                p += 1;
                if vlen >= 2 && b[p] == 0x80 {
                    p += 1;
                }
                start = p;
                end = (i + 1 + 1 + vlen).min(b.len());
            } else {
                start = p;
                end = b[start..].iter().position(|&x| x == 0).map(|e| start + e).unwrap_or(b.len());
            }
            if let Ok(s) = std::str::from_utf8(&b[start.min(b.len())..end]) {
                let clean = s.split("/TYPE=").next().unwrap_or(s).trim().trim_start_matches('\u{7f}').to_string();
                if !clean.is_empty() && clean.len() < 64 && !out.contains(&clean) {
                    out.push(clean);
                }
            }
        }
        i += 1;
    }
    out
}
fn parse(b: &[u8]) -> Option<V> {
    let from = parse_from(b).unwrap_or_default();
    if b.starts_with(&[0x8c, 0x82]) {
        for (i, &tag) in b.iter().enumerate().take(8192) {
            if tag != 0x83 {
                continue;
            }
            let url = &b[i + 1..];
            let end = url.iter().position(|x| *x == 0)?;
            let Ok(s) = std::str::from_utf8(&url[..end]) else {
                continue;
            };
            if (s.starts_with("https://") || s.starts_with("http://"))
                && s.bytes().all(|x| x.is_ascii_graphic())
                && !s.contains('@')
            {
                return Some(json!({"location":s,"from":from,"to":parse_addrs(b,0x97),"cc":parse_addrs(b,0x82)}));
            }
        }
    } else if b.starts_with(&[0x8c, 0x84]) {
        for (i, &tag) in b.iter().enumerate().take(65536).skip(2) {
            if tag == 0x84 {
                if let Some(parts) = multipart(b, i + 1) {
                    return Some(json!({"parts":parts,"from":from,"to":parse_addrs(b,0x97),"cc":parse_addrs(b,0x82)}));
                }
            }
        }
    }
    None
}
fn uintvar(n: usize, out: &mut Vec<u8>) {
    let mut tmp = vec![(n & 127) as u8];
    let mut n = n >> 7;
    while n > 0 {
        tmp.push((n & 127) as u8 | 128);
        n >>= 7;
    }
    tmp.reverse();
    out.extend(tmp);
}
fn cstr(v: &str, out: &mut Vec<u8>) {
    out.extend(v.bytes().filter(|b| *b != 0));
    out.push(0);
}
/// M-Send.req (OMA MMS 1.2 encapsulation): text part plus at most one attachment.
pub(crate) fn encode(spec: &V, data: &[u8]) -> Result<Vec<u8>, String> {
    let to: Vec<&str> = spec["to"].as_array().into_iter().flatten().filter_map(|x| x.as_str()).collect();
    if to.is_empty() || to.len() > 20 {
        return Err("A picture or group message needs 1 to 20 recipients".into());
    }
    if to.iter().any(|n| n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit() || b == b'+')) {
        return Err("Every recipient must be a phone number".into());
    }
    let text = s(&spec["text"]);
    let kind = s(&spec["type"]);
    let orig_name = s(&spec["name"]);
    let extra_parts = spec["parts"].as_array().cloned().unwrap_or_default();
    if text.trim().is_empty() && data.is_empty() && extra_parts.is_empty() {
        return Err("Type a message or attach a file".into());
    }
    if !data.is_empty() && (kind.is_empty() || !kind.bytes().all(|b| b.is_ascii_graphic()) || !kind.contains('/')) {
        return Err("Unknown attachment type".into());
    }
    let id: String = s(&spec["id"]).chars().filter(|c| c.is_ascii_alphanumeric()).take(40).collect();
    let mut b = vec![0x8c, 0x80, 0x98];
    cstr(if id.is_empty() { "T0" } else { &id }, &mut b);
    b.extend([0x8d, 0x92, 0x89, 0x01, 0x81]);
    for n in &to {
        b.push(0x97);
        cstr(&format!("{n}/TYPE=PLMN"), &mut b);
    }
    b.extend([0x86, 0x81, 0x90, 0x81, 0x84, 0xa3]);
    let mut parts: Vec<(Vec<u8>, Vec<u8>)> = vec![];
    if !text.is_empty() {
        let mut h = vec![0x03, 0x83, 0x81, 0xea, 0x8e];
        cstr("text.txt", &mut h);
        parts.push((h, text.as_bytes().to_vec()));
    }
    let safe_name = |raw: &str, mime: &str| -> String {
        let clean: String = raw.chars().filter(|c| c.is_ascii_graphic() && *c != '/' && *c != '\\').take(64).collect();
        if !clean.is_empty() { return clean; }
        let ext: String = mime.rsplit('/').next().unwrap_or("bin").chars().filter(|c| c.is_ascii_alphanumeric()).take(8).collect();
        format!("attachment.{ext}")
    };
    if !data.is_empty() {
        let mut h = vec![];
        cstr(kind, &mut h);
        h.push(0x8e);
        cstr(&safe_name(orig_name, kind), &mut h);
        parts.push((h, data.to_vec()));
    }
    for ep in &extra_parts {
        let ek = s(&ep["type"]);
        if ek.is_empty() || !ek.contains('/') { continue; }
        if let Ok(eb) = crate::docs::decode_base64(s(&ep["data"])) {
            if !eb.is_empty() {
                let mut h = vec![];
                cstr(ek, &mut h);
                h.push(0x8e);
                cstr(&safe_name(s(&ep["name"]), ek), &mut h);
                parts.push((h, eb));
            }
        }
    }
    uintvar(parts.len(), &mut b);
    for (h, d) in parts {
        uintvar(h.len(), &mut b);
        uintvar(d.len(), &mut b);
        b.extend(h);
        b.extend(d);
    }
    Ok(b)
}
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_local_filter_Core_mmsEncode(
    env: jni::JNIEnv,
    _: jni::objects::JClass,
    spec: jni::objects::JString,
    data: jni::objects::JByteArray,
) -> jni::sys::jbyteArray {
    let mut env = env;
    let spec: String = env.get_string(&spec).map(|x| x.into()).unwrap_or_default();
    let data = env.convert_byte_array(data).unwrap_or_default();
    let spec: V = serde_json::from_str(&spec).unwrap_or(V::Null);
    match encode(&spec, &data) {
        Ok(b) => env.byte_array_from_slice(&b).map(|x| x.into_raw()).unwrap_or(std::ptr::null_mut()),
        Err(_) => std::ptr::null_mut(),
    }
}
#[test]
fn mms_send_request_round_trips_through_the_reader() {
    let spec = json!({"to":["+17025550101","+17025550102"],"text":"Look at this","type":"image/jpeg","id":"T1"});
    let mut b = encode(&spec, b"\xff\xd8JPEGDATA").unwrap();
    assert_eq!(&b[..3], &[0x8c, 0x80, 0x98]);
    let want = b"\x97+17025550101/TYPE=PLMN\0\x97+17025550102/TYPE=PLMN\0";
    assert!(b.windows(want.len()).any(|w| w == want));
    b[1] = 0x84;
    let r = parse(&b).unwrap();
    assert_eq!(r["parts"][0][3], "Look at this");
    assert_eq!(r["parts"][1][0], "image/jpeg");
    let (at, n) = (r["parts"][1][1].as_u64().unwrap() as usize, r["parts"][1][2].as_u64().unwrap() as usize);
    assert_eq!(&b[at..at + n], b"\xff\xd8JPEGDATA");
    assert!(encode(&json!({"to":["Bank"],"text":"x"}), &[]).is_err());
    assert!(encode(&json!({"to":["+1"],"text":" "}), &[]).is_err());
    let long = "x".repeat(300);
    let r2 = parse(&{ let mut x = encode(&json!({"to":["+1"],"text":long}), &[]).unwrap(); x[1] = 0x84; x }).unwrap();
    assert_eq!(r2["parts"][0][3], json!(long));
}
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_local_filter_Core_mms(
    env: jni::JNIEnv,
    _: jni::objects::JClass,
    bytes: jni::objects::JByteArray,
) -> jni::sys::jstring {
    let result = env
        .convert_byte_array(bytes)
        .ok()
        .and_then(|b| parse(&b))
        .unwrap_or(V::Null);
    env.new_string(result.to_string())
        .map(|x| x.into_raw())
        .unwrap_or(std::ptr::null_mut())
}
#[test]
fn mms_parts() {
    let b = b"\x8c\x84\x84\x02\xb3\x80\x02\x01\x02\x83Hi\x01\x03\x9eabc";
    let r = parse(b).unwrap();
    assert_eq!(r["parts"][0][3], "Hi");
    assert_eq!(r["parts"][1][0], "image/jpeg");
    assert_eq!(r["parts"][1][1], 15);
    for n in 0..b.len() {
        assert!(parse(&b[..n]).is_none())
    }
    assert!(parse(b"\x8c\x82\x83file:///bad\0").is_none());
    assert_eq!(
        parse(b"\x8c\x82\x83http://mmsc/123\0").unwrap()["location"],
        "http://mmsc/123"
    );
}

#[test]
fn v011_retrieve_conf_exposes_to_and_cc_recipients() {
    let spec = json!({"to":["+17025550101","+17025550102"],"text":"Group photo","type":"image/jpeg","id":"T2"});
    let mut b = encode(&spec, b"\xff\xd8JPEGDATA").unwrap();
    b[1] = 0x84;
    let r = parse(&b).unwrap();
    assert_eq!(r["to"], json!(["+17025550101", "+17025550102"]), "To recipients are exposed: {r}");
    assert_eq!(r["cc"], json!([]));
}

#[test]
fn v012_addresses_after_content_type_are_ignored() {
    let spec = json!({"to":["+17025550101","+17025550102"],"text":"Group photo","type":"image/jpeg","id":"T3"});
    // Fake recipients hidden in the text body, which sits after Content-Type.
    let text = "Hi\u{97}+19995550199/TYPE=PLMN\0\u{82}+19995550198/TYPE=PLMN\0";
    let mut b = encode(&json!({"to":spec["to"],"text":text,"id":"T3"}), &[]).unwrap();
    b[1] = 0x84;
    let ct = b.iter().enumerate().skip(2).find(|(_, &x)| x == 0x84).unwrap().0;
    assert!(b[ct + 1..].windows(2).any(|w| w[0] == 0x97));
    let r = parse(&b).unwrap();
    assert_eq!(r["to"], json!(["+17025550101", "+17025550102"]), "body bytes must not inject To: {r}");
    assert_eq!(r["cc"], json!([]), "body bytes must not inject Cc: {r}");
    assert_eq!(parse_addrs(&b, 0x97), vec!["+17025550101".to_string(), "+17025550102".to_string()]);
    assert!(parse_addrs(&b, 0x82).is_empty());
    // A body that is nothing but fake address headers yields no recipients.
    let mut only_body = b[..ct + 1].to_vec();
    only_body.extend_from_slice(b"\x97+19995550199\0\x82+19995550198\0");
    // Only the real header recipients survive; the fake body ones are ignored.
    assert_eq!(parse_addrs(&only_body, 0x97), vec!["+17025550101".to_string(), "+17025550102".to_string()]);
    assert!(parse_addrs(&only_body, 0x82).is_empty());
}
