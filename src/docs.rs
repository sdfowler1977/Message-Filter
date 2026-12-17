//! Pure-Rust document text extraction for PDF, DOCX, TXT, MD and CSV.
//! Includes an RFC 1951 Inflate / zlib decoder and ZIP reader with zero external crates.

const MAX_OUT: usize = 512 * 1024;

struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    buf: u32,
    bits: u8,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0, buf: 0, bits: 0 }
    }
    fn read_bits(&mut self, n: u8) -> Result<u32, String> {
        while self.bits < n {
            let b = *self.data.get(self.pos).ok_or("unexpected EOF in deflate")?;
            self.pos += 1;
            self.buf |= (b as u32) << self.bits;
            self.bits += 8;
        }
        let mask = if n == 32 { u32::MAX } else { (1u32 << n) - 1 };
        let val = self.buf & mask;
        self.buf >>= n;
        self.bits -= n;
        Ok(val)
    }
    fn align_byte(&mut self) {
        let drop = self.bits & 7;
        self.buf >>= drop;
        self.bits -= drop;
    }
    fn read_u16_le(&mut self) -> Result<u16, String> {
        self.align_byte();
        let lo = self.read_bits(8)? as u16;
        let hi = self.read_bits(8)? as u16;
        Ok(lo | (hi << 8))
    }
}

struct Huff {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl Huff {
    fn build(lengths: &[u8]) -> Result<Self, String> {
        let mut counts = [0u16; 16];
        for &l in lengths {
            if l as usize >= 16 { return Err("invalid huffman length".into()); }
            if l > 0 { counts[l as usize] += 1; }
        }
        let mut offsets = [0u16; 16];
        let mut total = 0u16;
        for i in 1..16 {
            offsets[i] = total;
            total = total.checked_add(counts[i]).ok_or("huffman overflow")?;
        }
        let mut symbols = vec![0u16; total as usize];
        for (sym, &l) in lengths.iter().enumerate() {
            if l > 0 {
                let idx = offsets[l as usize] as usize;
                symbols[idx] = sym as u16;
                offsets[l as usize] += 1;
            }
        }
        Ok(Self { counts, symbols })
    }

    fn decode(&self, r: &mut BitReader) -> Result<u16, String> {
        let mut code: i32 = 0;
        let mut first: i32 = 0;
        let mut index: i32 = 0;
        for len in 1..16 {
            code |= r.read_bits(1)? as i32;
            let count = self.counts[len] as i32;
            if code - count < first {
                return Ok(self.symbols[(index + (code - first)) as usize]);
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err("invalid huffman code".into())
    }
}

fn fixed_tables() -> (Huff, Huff) {
    let mut lit = [0u8; 288];
    for i in 0..=143 { lit[i] = 8; }
    for i in 144..=255 { lit[i] = 9; }
    for i in 256..=279 { lit[i] = 7; }
    for i in 280..=287 { lit[i] = 8; }
    let dist = [5u8; 32];
    (Huff::build(&lit).unwrap(), Huff::build(&dist).unwrap())
}

pub fn inflate_raw(data: &[u8]) -> Result<Vec<u8>, String> {
    const LEN_BASE: [u16; 29] = [
        3,4,5,6,7,8,9,10,11,13,15,17,19,23,27,31,35,43,51,59,67,83,99,115,131,163,195,227,258
    ];
    const LEN_EXT: [u8; 29] = [
        0,0,0,0,0,0,0,0,1,1,1,1,2,2,2,2,3,3,3,3,4,4,4,4,5,5,5,5,0
    ];
    const DIST_BASE: [u16; 30] = [
        1,2,3,4,5,7,9,13,17,25,33,49,65,97,129,193,257,385,513,769,
        1025,1537,2049,3073,4097,6145,8193,12289,16385,24577
    ];
    const DIST_EXT: [u8; 30] = [
        0,0,0,0,1,1,2,2,3,3,4,4,5,5,6,6,7,7,8,8,9,9,10,10,11,11,12,12,13,13
    ];
    const CL_ORDER: [usize; 19] = [16,17,18,0,8,7,9,6,10,5,11,4,12,3,13,2,14,1,15];

    let mut r = BitReader::new(data);
    let mut out = Vec::new();
    loop {
        let bfinal = r.read_bits(1)?;
        let btype = r.read_bits(2)?;
        if btype == 0 {
            let len = r.read_u16_le()? as usize;
            let nlen = r.read_u16_le()?;
            if (len as u16) != !nlen { return Err("bad stored block length".into()); }
            for _ in 0..len {
                if out.len() >= MAX_OUT { return Ok(out); }
                out.push(r.read_bits(8)? as u8);
            }
        } else if btype == 1 || btype == 2 {
            let (lit_h, dist_h) = if btype == 1 {
                fixed_tables()
            } else {
                let hlit = r.read_bits(5)? as usize + 257;
                let hdist = r.read_bits(5)? as usize + 1;
                let hclen = r.read_bits(4)? as usize + 4;
                let mut cl = [0u8; 19];
                for i in 0..hclen {
                    cl[CL_ORDER[i]] = r.read_bits(3)? as u8;
                }
                let cl_h = Huff::build(&cl)?;
                let total = hlit + hdist;
                let mut lens = Vec::with_capacity(total);
                while lens.len() < total {
                    let sym = cl_h.decode(&mut r)?;
                    if sym < 16 {
                        lens.push(sym as u8);
                    } else if sym == 16 {
                        let prev = *lens.last().ok_or("bad repeat")?;
                        let rep = r.read_bits(2)? as usize + 3;
                        for _ in 0..rep { lens.push(prev); }
                    } else if sym == 17 {
                        let rep = r.read_bits(3)? as usize + 3;
                        for _ in 0..rep { lens.push(0); }
                    } else if sym == 18 {
                        let rep = r.read_bits(7)? as usize + 11;
                        for _ in 0..rep { lens.push(0); }
                    } else {
                        return Err("invalid cl symbol".into());
                    }
                }
                (Huff::build(&lens[..hlit])?, Huff::build(&lens[hlit..total])?)
            };
            loop {
                let sym = lit_h.decode(&mut r)?;
                if sym < 256 {
                    if out.len() >= MAX_OUT { return Ok(out); }
                    out.push(sym as u8);
                } else if sym == 256 {
                    break;
                } else {
                    let idx = (sym - 257) as usize;
                    if idx >= 29 { return Err("invalid length symbol".into()); }
                    let length = LEN_BASE[idx] as usize + r.read_bits(LEN_EXT[idx])? as usize;
                    let dsym = dist_h.decode(&mut r)? as usize;
                    if dsym >= 30 { return Err("invalid dist symbol".into()); }
                    let dist = DIST_BASE[dsym] as usize + r.read_bits(DIST_EXT[dsym])? as usize;
                    if dist == 0 || dist > out.len() { return Err("invalid backreference".into()); }
                    for _ in 0..length {
                        if out.len() >= MAX_OUT { return Ok(out); }
                        let b = out[out.len() - dist];
                        out.push(b);
                    }
                }
            }
        } else {
            return Err("invalid deflate block type".into());
        }
        if bfinal != 0 { break; }
    }
    Ok(out)
}

pub fn inflate_zlib(data: &[u8]) -> Result<Vec<u8>, String> {
    if data.len() < 2 { return Err("short zlib stream".into()); }
    let cmf = data[0];
    let flg = data[1];
    if (cmf & 0x0f) != 8 || (((cmf as u16) * 256 + (flg as u16)) % 31) != 0 {
        return inflate_raw(data);
    }
    let start = if (flg & 0x20) != 0 { 6 } else { 2 };
    if start > data.len() { return Err("truncated zlib header".into()); }
    inflate_raw(&data[start..])
}

fn u16le(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}
fn u32le(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

pub fn zip_read_entry(zip: &[u8], target: &str) -> Result<Vec<u8>, String> {
    let search_start = zip.len().saturating_sub(65557);
    let mut eocd = None;
    for i in (search_start..=zip.len().saturating_sub(22)).rev() {
        if &zip[i..i + 4] == b"PK\x05\x06" {
            eocd = Some(i);
            break;
        }
    }
    let eocd = eocd.ok_or("not a valid ZIP archive")?;
    let cd_offset = u32le(zip, eocd + 16) as usize;
    let cd_entries = u16le(zip, eocd + 10) as usize;
    let mut pos = cd_offset;
    for _ in 0..cd_entries {
        if pos + 46 > zip.len() || &zip[pos..pos + 4] != b"PK\x01\x02" {
            return Err("corrupt ZIP central directory".into());
        }
        let method = u16le(zip, pos + 10);
        let comp_size = u32le(zip, pos + 20) as usize;
        let name_len = u16le(zip, pos + 28) as usize;
        let extra_len = u16le(zip, pos + 30) as usize;
        let comment_len = u16le(zip, pos + 32) as usize;
        let lfh_offset = u32le(zip, pos + 42) as usize;
        let name = std::str::from_utf8(zip.get(pos + 46..pos + 46 + name_len).ok_or("bad name")?)
            .unwrap_or("");
        if name == target {
            if lfh_offset + 30 > zip.len() || &zip[lfh_offset..lfh_offset + 4] != b"PK\x03\x04" {
                return Err("corrupt ZIP local header".into());
            }
            let l_name = u16le(zip, lfh_offset + 26) as usize;
            let l_extra = u16le(zip, lfh_offset + 28) as usize;
            let data_start = lfh_offset + 30 + l_name + l_extra;
            let data_end = data_start.checked_add(comp_size).ok_or("overflow")?;
            let slice = zip.get(data_start..data_end).ok_or("truncated ZIP entry")?;
            return match method {
                0 => Ok(slice.to_vec()),
                8 => inflate_raw(slice),
                _ => Err(format!("unsupported ZIP compression method {method}")),
            };
        }
        pos += 46 + name_len + extra_len + comment_len;
    }
    Err(format!("ZIP entry {target} not found"))
}

fn decode_xml_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'&' {
            if let Some(semi) = s[i..].find(';') {
                let ent = &s[i + 1..i + semi];
                if let Some(ch) = match ent {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                        u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32)
                    }
                    _ if ent.starts_with('#') => {
                        ent[1..].parse::<u32>().ok().and_then(char::from_u32)
                    }
                    _ => None,
                } {
                    out.push(ch);
                    i += semi + 1;
                    continue;
                }
            }
        }
        let ch = s[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

pub fn extract_docx(bytes: &[u8]) -> Result<String, String> {
    let xml_bytes = zip_read_entry(bytes, "word/document.xml")?;
    let xml = String::from_utf8_lossy(&xml_bytes);
    let mut out = String::new();
    let mut i = 0;
    let len = xml.len();
    while i < len {
        if let Some(lt) = xml[i..].find('<') {
            i += lt;
            let Some(gt) = xml[i..].find('>') else { break; };
            let tag = &xml[i + 1..i + gt];
            let next_i = i + gt + 1;
            if tag.starts_with("w:t") && (tag.len() == 3 || tag.as_bytes()[3] == b' ' || tag.as_bytes()[3] == b'/') {
                if !tag.ends_with('/') {
                    if let Some(close) = xml[next_i..].find("</w:t>") {
                        out.push_str(&decode_xml_entities(&xml[next_i..next_i + close]));
                        i = next_i + close + 6;
                        continue;
                    }
                }
            } else if tag == "/w:p" || tag == "w:br" || tag == "w:br/" || tag.starts_with("w:br ") {
                if !out.ends_with('\n') && !out.is_empty() {
                    out.push('\n');
                }
            } else if tag == "w:tab" || tag == "w:tab/" {
                out.push('\t');
            }
            i = next_i;
        } else {
            break;
        }
    }
    Ok(out.trim().to_string())
}

fn find_bytes(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    hay.get(from..)?.windows(needle.len()).position(|w| w == needle).map(|p| from + p)
}

fn decode_pdf_literal(raw: &[u8]) -> String {
    let mut bytes = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'\\' && i + 1 < raw.len() {
            i += 1;
            match raw[i] {
                b'n' => { bytes.push(b'\n'); i += 1; }
                b'r' => { bytes.push(b'\r'); i += 1; }
                b't' => { bytes.push(b'\t'); i += 1; }
                b'b' => { bytes.push(0x08); i += 1; }
                b'f' => { bytes.push(0x0c); i += 1; }
                b'(' | b')' | b'\\' => { bytes.push(raw[i]); i += 1; }
                b'\r' => {
                    i += 1;
                    if i < raw.len() && raw[i] == b'\n' { i += 1; }
                }
                b'\n' => { i += 1; }
                b'0'..=b'7' => {
                    let mut val = (raw[i] - b'0') as u32;
                    i += 1;
                    for _ in 0..2 {
                        if i < raw.len() && (b'0'..=b'7').contains(&raw[i]) {
                            val = val * 8 + (raw[i] - b'0') as u32;
                            i += 1;
                        } else { break; }
                    }
                    bytes.push((val & 0xff) as u8);
                }
                other => { bytes.push(other); i += 1; }
            }
        } else {
            bytes.push(raw[i]);
            i += 1;
        }
    }
    decode_pdf_bytes(&bytes)
}

fn decode_pdf_hex(raw: &[u8]) -> String {
    let mut nibbles = Vec::new();
    for &b in raw {
        let v = match b {
            b'0'..=b'9' => b - b'0',
            b'a'..=b'f' => b - b'a' + 10,
            b'A'..=b'F' => b - b'A' + 10,
            _ => continue,
        };
        nibbles.push(v);
    }
    if nibbles.len() % 2 == 1 { nibbles.push(0); }
    let mut bytes = Vec::with_capacity(nibbles.len() / 2);
    for c in nibbles.chunks_exact(2) {
        bytes.push((c[0] << 4) | c[1]);
    }
    decode_pdf_bytes(&bytes)
}

fn decode_pdf_bytes(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes[0] == 0xfe && bytes[1] == 0xff {
        let u16s: Vec<u16> = bytes[2..].chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
        return String::from_utf16_lossy(&u16s);
    }
    let mut s = String::with_capacity(bytes.len());
    for &b in bytes {
        if b == b'\n' || b == b'\r' || b == b'\t' || (0x20..=0x7e).contains(&b) {
            s.push(b as char);
        } else if b >= 0xa0 {
            s.push(b as char);
        }
    }
    s
}

fn extract_pdf_ops(stream: &[u8], out: &mut String) {
    let mut i = 0;
    let n = stream.len();
    let mut last_str: Option<String> = None;
    let mut in_array = false;
    let mut arr_buf = String::new();
    while i < n && out.len() < MAX_OUT {
        let b = stream[i];
        if b == b'(' {
            let start = i + 1;
            i += 1;
            let mut depth = 1i32;
            while i < n && depth > 0 {
                if stream[i] == b'\\' { i += 2; continue; }
                if stream[i] == b'(' { depth += 1; }
                else if stream[i] == b')' { depth -= 1; }
                i += 1;
            }
            let end = if depth == 0 { i - 1 } else { n };
            let s = decode_pdf_literal(&stream[start..end]);
            if in_array { arr_buf.push_str(&s); } else { last_str = Some(s); }
        } else if b == b'<' && i + 1 < n && stream[i + 1] != b'<' {
            let start = i + 1;
            i += 1;
            while i < n && stream[i] != b'>' { i += 1; }
            let s = decode_pdf_hex(&stream[start..i]);
            if i < n { i += 1; }
            if in_array { arr_buf.push_str(&s); } else { last_str = Some(s); }
        } else if b == b'[' {
            in_array = true;
            arr_buf.clear();
            i += 1;
        } else if b == b']' && in_array {
            in_array = false;
            last_str = Some(std::mem::take(&mut arr_buf));
            i += 1;
        } else if b == b'T' && i + 1 < n {
            let next = stream[i + 1];
            if next == b'j' || next == b'J' {
                if let Some(s) = last_str.take() {
                    if !s.is_empty() {
                        if !out.is_empty() && !out.ends_with('\n') && !out.ends_with(' ') && !s.starts_with(' ') {
                            out.push(' ');
                        }
                        out.push_str(&s);
                    }
                }
                i += 2;
            } else if next == b'*' || next == b'd' || next == b'D' {
                if !out.is_empty() && !out.ends_with('\n') { out.push('\n'); }
                i += 2;
            } else {
                i += 1;
            }
        } else if b == b'\'' || b == b'"' {
            if let Some(s) = last_str.take() {
                if !s.is_empty() {
                    if !out.is_empty() && !out.ends_with('\n') { out.push('\n'); }
                    out.push_str(&s);
                }
            }
            i += 1;
        } else {
            i += 1;
        }
    }
}

pub fn extract_pdf(bytes: &[u8]) -> Result<String, String> {
    if !bytes.starts_with(b"%PDF") && find_bytes(bytes, b"%PDF", 0).is_none() {
        return Err("not a PDF file".into());
    }
    let mut out = String::new();
    let mut pos = 0;
    while let Some(s_idx) = find_bytes(bytes, b"stream", pos) {
        let dict_start = s_idx.saturating_sub(512);
        let dict = &bytes[dict_start..s_idx];
        let is_flate = find_bytes(dict, b"FlateDecode", 0).is_some();
        let is_image = find_bytes(dict, b"/Subtype /Image", 0).is_some()
            || find_bytes(dict, b"/Subtype/Image", 0).is_some();

        let mut data_start = s_idx + 6;
        if bytes.get(data_start) == Some(&b'\r') { data_start += 1; }
        if bytes.get(data_start) == Some(&b'\n') { data_start += 1; }
        let Some(e_idx) = find_bytes(bytes, b"endstream", data_start) else { break; };
        let mut data_end = e_idx;
        while data_end > data_start && matches!(bytes[data_end - 1], b'\r' | b'\n') {
            data_end -= 1;
        }
        pos = e_idx + 9;
        if is_image { continue; }
        let raw = &bytes[data_start..data_end];
        if is_flate {
            if let Ok(decompressed) = inflate_zlib(raw) {
                extract_pdf_ops(&decompressed, &mut out);
            }
        } else {
            extract_pdf_ops(raw, &mut out);
        }
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        if out.len() >= MAX_OUT { break; }
    }
    Ok(out.trim().to_string())
}

pub fn decode_base64(input: &str) -> Result<Vec<u8>, String> {
    let mut vals = Vec::with_capacity(input.len());
    for b in input.bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\r' | b'\n' | b' ' | b'\t' => continue,
            _ => return Err("invalid base64".into()),
        };
        vals.push(v);
    }
    let mut out = Vec::with_capacity(vals.len() * 3 / 4);
    let mut i = 0;
    while i + 1 < vals.len() {
        let a = vals[i];
        let b = vals[i + 1];
        out.push((a << 2) | (b >> 4));
        if i + 2 < vals.len() {
            let c = vals[i + 2];
            out.push((b << 4) | (c >> 2));
            if i + 3 < vals.len() {
                let d = vals[i + 3];
                out.push((c << 6) | d);
            }
        }
        i += 4;
    }
    Ok(out)
}

pub fn extract_document(name: &str, mime: &str, bytes: &[u8]) -> Result<String, String> {
    let lower_name = name.to_ascii_lowercase();
    let lower_mime = mime.to_ascii_lowercase();
    if lower_name.ends_with(".pdf") || lower_mime == "application/pdf" || bytes.starts_with(b"%PDF") {
        extract_pdf(bytes)
    } else if lower_name.ends_with(".docx")
        || lower_mime.contains("wordprocessingml")
        || (bytes.starts_with(b"PK\x03\x04") && zip_read_entry(bytes, "word/document.xml").is_ok())
    {
        extract_docx(bytes)
    } else if lower_name.ends_with(".txt")
        || lower_name.ends_with(".md")
        || lower_name.ends_with(".csv")
        || lower_name.ends_with(".json")
        || lower_name.ends_with(".vcf")
        || lower_mime.starts_with("text/")
    {
        let s = String::from_utf8_lossy(bytes);
        Ok(s.chars().take(MAX_OUT).collect::<String>().trim().to_string())
    } else {
        Err(format!("unsupported document format ({name})"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stored_zlib(payload: &[u8]) -> Vec<u8> {
        let mut v = vec![0x78, 0x01, 0x01];
        let len = payload.len() as u16;
        v.extend_from_slice(&len.to_le_bytes());
        v.extend_from_slice(&(!len).to_le_bytes());
        v.extend_from_slice(payload);
        v.extend_from_slice(&[0, 0, 0, 0]);
        v
    }

    fn make_stored_zip(name: &str, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let lfh_off = out.len() as u32;
        out.extend_from_slice(b"PK\x03\x04");
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(data);
        let cd_off = out.len() as u32;
        out.extend_from_slice(b"PK\x01\x02");
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&lfh_off.to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        let cd_size = out.len() as u32 - cd_off;
        out.extend_from_slice(b"PK\x05\x06");
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_off.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    #[test]
    fn extracts_flate_pdf_and_docx_and_text() {
        let content = b"BT /F1 12 Tf (Invoice #402: Total due is $250) Tj T* [(Due ) -10 (Friday)] TJ ET";
        let z = stored_zlib(content);
        let mut pdf = b"%PDF-1.4\n1 0 obj << /Filter /FlateDecode >>\nstream\n".to_vec();
        pdf.extend_from_slice(&z);
        pdf.extend_from_slice(b"\nendstream\nendobj\n%%EOF");
        let txt = extract_document("invoice.pdf", "application/pdf", &pdf).unwrap();
        assert!(txt.contains("Invoice #402: Total due is $250"), "got: {txt}");
        assert!(txt.contains("Due Friday"), "got: {txt}");

        let xml = br#"<?xml version="1.0"?><w:document><w:body><w:p><w:r><w:t>Hello &amp; welcome</w:t></w:r></w:p><w:p><w:r><w:t>Quote: $1,200</w:t></w:r></w:p></w:body></w:document>"#;
        let docx = make_stored_zip("word/document.xml", xml);
        let dtxt = extract_document("quote.docx", "application/vnd.openxmlformats-officedocument.wordprocessingml.document", &docx).unwrap();
        assert_eq!(dtxt, "Hello & welcome\nQuote: $1,200");

        let csv = extract_document("prices.csv", "text/csv", b"item,price\nWash,$40\n").unwrap();
        assert!(csv.contains("Wash,$40"));
    }

    #[test]
    fn inflates_real_fixed_huffman_deflate() {
        let z = [0x78, 0x9c, 0xf3, 0x48, 0xcd, 0xc9, 0xc9, 0x57, 0x28, 0xcf, 0x2f, 0xca, 0x49, 0x01, 0x00, 0x18, 0xab, 0x04, 0x3d];
        let dec = inflate_zlib(&z).unwrap();
        assert_eq!(dec, b"Hello world");
    }
}
