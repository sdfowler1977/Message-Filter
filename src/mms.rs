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
        let m = media(b.get(p..start)?, &mut 0)?;
        let bytes = b.get(start..end)?;
        if m == "text/plain" {
            parts.push(json!([
                m,
                start,
                n,
                String::from_utf8_lossy(&bytes[..n.min(20000)])
            ]));
        } else if matches!(
            m.as_str(),
            "image/gif"
                | "image/png"
                | "image/jpeg"
                | "image/webp"
                | "image/heic"
                | "video/mp4"
                | "audio/amr"
                | "audio/mpeg"
                | "audio/mp4"
                | "video/3gpp"
                | "application/pdf"
                | "text/x-vcard"
        ) {
            parts.push(json!([m, start, n, ""]));
        }
        p = end;
    }
    (p == b.len() && !parts.is_empty()).then(|| json!(parts))
}
fn parse(b: &[u8]) -> Option<V> {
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
                return Some(json!({"location":s}));
            }
        }
    } else if b.starts_with(&[0x8c, 0x84]) {
        for (i, &tag) in b.iter().enumerate().take(65536).skip(2) {
            if tag == 0x84 {
                if let Some(parts) = multipart(b, i + 1) {
                    return Some(json!({"parts":parts}));
                }
            }
        }
    }
    None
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
