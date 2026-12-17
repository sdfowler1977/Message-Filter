//! Pure-Rust document text extraction for PDF (FlateDecode, PNG/TIFF Predictor,
//! ToUnicode CMap/CIDFont, ObjStm, TJ kerning spacing), DOCX, XLSX, PPTX, ODT,
//! RTF, EML, TXT, MD and CSV. Zero external crates.
use std::collections::HashMap;

const MAX_OUT: usize = 512 * 1024;

// --- RFC 1951 Inflate + RFC 1950 Zlib ---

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

// --- Pure-Rust ZIP reader (for DOCX, XLSX, PPTX, ODT) ---

fn u16le(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}
fn u32le(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

pub fn zip_list_entries(zip: &[u8]) -> Result<Vec<String>, String> {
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
    let mut names = Vec::with_capacity(cd_entries);
    for _ in 0..cd_entries {
        if pos + 46 > zip.len() || &zip[pos..pos + 4] != b"PK\x01\x02" { break; }
        let name_len = u16le(zip, pos + 28) as usize;
        let extra_len = u16le(zip, pos + 30) as usize;
        let comment_len = u16le(zip, pos + 32) as usize;
        if let Some(s) = zip.get(pos + 46..pos + 46 + name_len).and_then(|x| std::str::from_utf8(x).ok()) {
            names.push(s.to_string());
        }
        pos += 46 + name_len + extra_len + comment_len;
    }
    Ok(names)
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
                    "nbsp" => Some(' '),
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

fn extract_xml_tag_text(xml: &str, text_tag: &str, break_tags: &[&str]) -> String {
    let close_pat = format!("</{text_tag}>");
    let mut out = String::new();
    let mut i = 0;
    let len = xml.len();
    while i < len && out.len() < MAX_OUT {
        if let Some(lt) = xml[i..].find('<') {
            i += lt;
            let Some(gt) = xml[i..].find('>') else { break; };
            let tag = &xml[i + 1..i + gt];
            let next_i = i + gt + 1;
            if tag.starts_with(text_tag)
                && (tag.len() == text_tag.len()
                    || tag.as_bytes()[text_tag.len()] == b' '
                    || tag.as_bytes()[text_tag.len()] == b'/')
            {
                if !tag.ends_with('/') {
                    if let Some(close) = xml[next_i..].find(&close_pat) {
                        out.push_str(&decode_xml_entities(&xml[next_i..next_i + close]));
                        i = next_i + close + close_pat.len();
                        continue;
                    }
                }
            } else if break_tags.iter().any(|bt| tag == *bt || tag.starts_with(&format!("{bt} "))) {
                if !out.ends_with('\n') && !out.is_empty() {
                    out.push('\n');
                }
            } else if tag == "w:tab" || tag == "w:tab/" || tag == "text:tab/" {
                out.push('\t');
            }
            i = next_i;
        } else {
            break;
        }
    }
    out.trim().to_string()
}

pub fn extract_docx(bytes: &[u8]) -> Result<String, String> {
    let xml_bytes = zip_read_entry(bytes, "word/document.xml")?;
    let xml = String::from_utf8_lossy(&xml_bytes);
    Ok(extract_xml_tag_text(&xml, "w:t", &["/w:p", "w:br", "w:br/"]))
}

pub fn extract_xlsx(bytes: &[u8]) -> Result<String, String> {
    let mut shared: Vec<String> = Vec::new();
    if let Ok(ss_bytes) = zip_read_entry(bytes, "xl/sharedStrings.xml") {
        let ss = String::from_utf8_lossy(&ss_bytes);
        let mut pos = 0;
        while let Some(si_start) = ss[pos..].find("<si") {
            let s0 = pos + si_start;
            let Some(si_end) = ss[s0..].find("</si>") else { break; };
            let chunk = &ss[s0..s0 + si_end];
            shared.push(extract_xml_tag_text(chunk, "t", &[]));
            pos = s0 + si_end + 5;
        }
    }
    let mut sheets: Vec<String> = zip_list_entries(bytes)?
        .into_iter()
        .filter(|n| n.starts_with("xl/worksheets/sheet") && n.ends_with(".xml"))
        .collect();
    sheets.sort();
    let mut out = String::new();
    for sh in sheets {
        let Ok(sb) = zip_read_entry(bytes, &sh) else { continue; };
        let xml = String::from_utf8_lossy(&sb);
        let mut pos = 0;
        while let Some(r0) = xml[pos..].find("<row") {
            let rs = pos + r0;
            let Some(re) = xml[rs..].find("</row>") else { break; };
            let row_xml = &xml[rs..rs + re];
            let mut cells: Vec<String> = Vec::new();
            let mut cp = 0;
            while let Some(c0) = row_xml[cp..].find("<c") {
                let cs = cp + c0;
                let Some(ce) = row_xml[cs..].find("</c>") else { break; };
                let cell = &row_xml[cs..cs + ce];
                let is_shared = cell.contains("t=\"s\"");
                let is_inline = cell.contains("t=\"inlineStr\"");
                if is_inline {
                    let val = extract_xml_tag_text(cell, "t", &[]);
                    if !val.is_empty() { cells.push(val); }
                } else if let Some(v0) = cell.find("<v>") {
                    if let Some(ve) = cell[v0 + 3..].find("</v>") {
                        let raw = decode_xml_entities(&cell[v0 + 3..v0 + 3 + ve]);
                        if is_shared {
                            if let Ok(idx) = raw.trim().parse::<usize>() {
                                if let Some(s) = shared.get(idx) {
                                    cells.push(s.clone());
                                }
                            }
                        } else {
                            cells.push(raw);
                        }
                    }
                }
                cp = cs + ce + 4;
            }
            if !cells.is_empty() {
                if !out.is_empty() { out.push('\n'); }
                out.push_str(&cells.join("\t"));
            }
            pos = rs + re + 6;
            if out.len() >= MAX_OUT { break; }
        }
    }
    Ok(out.trim().to_string())
}

pub fn extract_pptx(bytes: &[u8]) -> Result<String, String> {
    let mut slides: Vec<String> = zip_list_entries(bytes)?
        .into_iter()
        .filter(|n| n.starts_with("ppt/slides/slide") && n.ends_with(".xml"))
        .collect();
    slides.sort_by_key(|n| {
        n.trim_start_matches("ppt/slides/slide")
            .trim_end_matches(".xml")
            .parse::<u32>()
            .unwrap_or(0)
    });
    let mut out = String::new();
    for sl in slides {
        let Ok(sb) = zip_read_entry(bytes, &sl) else { continue; };
        let xml = String::from_utf8_lossy(&sb);
        let txt = extract_xml_tag_text(&xml, "a:t", &["/a:p", "a:br", "a:br/"]);
        if !txt.is_empty() {
            if !out.is_empty() { out.push('\n'); }
            out.push_str(&txt);
        }
    }
    Ok(out.trim().to_string())
}

pub fn extract_odt(bytes: &[u8]) -> Result<String, String> {
    let xml_bytes = zip_read_entry(bytes, "content.xml")?;
    let xml = String::from_utf8_lossy(&xml_bytes);
    let mut out = String::new();
    let mut i = 0;
    let mut in_tag = false;
    let mut tag_buf = String::new();
    let bytes_s = xml.as_bytes();
    while i < bytes_s.len() && out.len() < MAX_OUT {
        let c = bytes_s[i];
        if c == b'<' {
            in_tag = true;
            tag_buf.clear();
            i += 1;
        } else if c == b'>' && in_tag {
            in_tag = false;
            if tag_buf == "/text:p" || tag_buf == "/text:h" || tag_buf.starts_with("text:line-break") {
                if !out.ends_with('\n') && !out.is_empty() { out.push('\n'); }
            } else if tag_buf.starts_with("text:tab") {
                out.push('\t');
            }
            i += 1;
        } else if in_tag {
            tag_buf.push(c as char);
            i += 1;
        } else {
            let start = i;
            while i < bytes_s.len() && bytes_s[i] != b'<' { i += 1; }
            out.push_str(&decode_xml_entities(&xml[start..i]));
        }
    }
    Ok(out.trim().to_string())
}

pub fn extract_rtf(bytes: &[u8]) -> Result<String, String> {
    let s = String::from_utf8_lossy(bytes);
    let b = s.as_bytes();
    let mut out = String::new();
    let mut i = 0;
    let mut skip_depth: i32 = 0;
    let mut depth: i32 = 0;
    while i < b.len() && out.len() < MAX_OUT {
        match b[i] {
            b'{' => {
                depth += 1;
                // Skip header/fonttbl/colortbl/stylesheet/info/pict groups
                let rest = &s[i + 1..];
                if skip_depth == 0 && (rest.starts_with(r"\*")
                    || rest.starts_with(r"\fonttbl")
                    || rest.starts_with(r"\colortbl")
                    || rest.starts_with(r"\stylesheet")
                    || rest.starts_with(r"\info")
                    || rest.starts_with(r"\pict"))
                {
                    skip_depth = depth;
                }
                i += 1;
            }
            b'}' => {
                if skip_depth == depth { skip_depth = 0; }
                depth = (depth - 1).max(0);
                i += 1;
            }
            b'\\' if i + 1 < b.len() => {
                i += 1;
                if skip_depth > 0 {
                    i += 1;
                    continue;
                }
                match b[i] {
                    b'\\' | b'{' | b'}' => { out.push(b[i] as char); i += 1; }
                    b'~' => { out.push(' '); i += 1; }
                    b'\'' if i + 2 < b.len() => {
                        if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                            out.push(v as char);
                        }
                        i += 3;
                    }
                    b'\n' | b'\r' => { out.push('\n'); i += 1; }
                    _ if b[i].is_ascii_alphabetic() => {
                        let start = i;
                        while i < b.len() && b[i].is_ascii_alphabetic() { i += 1; }
                        let word = &s[start..i];
                        let num_start = i;
                        if i < b.len() && (b[i] == b'-' || b[i].is_ascii_digit()) {
                            i += 1;
                            while i < b.len() && b[i].is_ascii_digit() { i += 1; }
                        }
                        let num_str = &s[num_start..i];
                        if i < b.len() && b[i] == b' ' { i += 1; }
                        match word {
                            "par" | "line" => { if !out.ends_with('\n') && !out.is_empty() { out.push('\n'); } }
                            "tab" => out.push('\t'),
                            "u" => {
                                if let Ok(n) = num_str.parse::<i32>() {
                                    let cp = if n < 0 { (n + 65536) as u32 } else { n as u32 };
                                    if let Some(ch) = char::from_u32(cp) { out.push(ch); }
                                }
                                if i < b.len() && b[i] == b'?' { i += 1; }
                            }
                            _ => (),
                        }
                    }
                    _ => { i += 1; }
                }
            }
            b'\r' | b'\n' => { i += 1; }
            other => {
                if skip_depth == 0 { out.push(other as char); }
                i += 1;
            }
        }
    }
    Ok(out.trim().to_string())
}

fn decode_qp(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'=' && i + 1 < b.len() {
            if b[i + 1] == b'\n' { i += 2; continue; }
            if b[i + 1] == b'\r' && i + 2 < b.len() && b[i + 2] == b'\n' { i += 3; continue; }
            if i + 2 < b.len() {
                if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn extract_eml(bytes: &[u8]) -> Result<String, String> {
    let raw = String::from_utf8_lossy(bytes);
    let split = raw.find("\r\n\r\n").map(|p| (p, 4)).or_else(|| raw.find("\n\n").map(|p| (p, 2)));
    let (hdrs, body) = match split {
        Some((p, sep)) => (&raw[..p], &raw[p + sep..]),
        None => ("", raw.as_ref()),
    };
    let mut out = String::new();
    let mut cte = String::new();
    for line in hdrs.lines() {
        let low = line.to_ascii_lowercase();
        if low.starts_with("subject:") || low.starts_with("from:") || low.starts_with("date:") {
            out.push_str(line.trim());
            out.push('\n');
        } else if let Some(v) = low.strip_prefix("content-transfer-encoding:") {
            cte = v.trim().to_string();
        }
    }
    let decoded = if cte.contains("base64") {
        decode_base64(body).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_else(|_| body.to_string())
    } else if cte.contains("quoted-printable") {
        decode_qp(body)
    } else {
        body.to_string()
    };
    // Strip simple HTML tags if body looks like HTML
    let clean = if decoded.contains("<html") || decoded.contains("<body") || decoded.contains("<p>") {
        let mut s = String::new();
        let mut in_tag = false;
        for ch in decoded.chars() {
            if ch == '<' { in_tag = true; }
            else if ch == '>' { in_tag = false; }
            else if !in_tag { s.push(ch); }
        }
        decode_xml_entities(&s)
    } else {
        decoded
    };
    if !out.is_empty() && !clean.trim().is_empty() { out.push('\n'); }
    out.push_str(clean.trim());
    Ok(out.trim().to_string())
}

// --- Pure-Rust PDF text extractor (FlateDecode, PNG/TIFF Predictor, ObjStm, ToUnicode CMap, TJ kerning) ---

fn find_bytes(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    hay.get(from..)?.windows(needle.len()).position(|w| w == needle).map(|p| from + p)
}

fn parse_dict_int(dict: &[u8], key: &[u8]) -> Option<usize> {
    let idx = find_bytes(dict, key, 0)?;
    let mut p = idx + key.len();
    while p < dict.len() && matches!(dict[p], b' ' | b'\t' | b'\r' | b'\n') { p += 1; }
    let start = p;
    while p < dict.len() && dict[p].is_ascii_digit() { p += 1; }
    std::str::from_utf8(&dict[start..p]).ok()?.parse().ok()
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let (a, b, c) = (a as i32, b as i32, c as i32);
    let p = a + b - c;
    let pa = (p - a).abs();
    let pb = (p - b).abs();
    let pc = (p - c).abs();
    if pa <= pb && pa <= pc { a as u8 } else if pb <= pc { b as u8 } else { c as u8 }
}

fn unfilter_predictor(data: &[u8], predictor: usize, columns: usize) -> Vec<u8> {
    if predictor == 2 && columns > 0 {
        let mut out = data.to_vec();
        for row in out.chunks_mut(columns) {
            for i in 1..row.len() {
                row[i] = row[i].wrapping_add(row[i - 1]);
            }
        }
        return out;
    }
    if predictor >= 10 && columns > 0 {
        let stride = columns + 1;
        let mut out = Vec::with_capacity(data.len());
        let mut prev = vec![0u8; columns];
        for row in data.chunks(stride) {
            if row.len() < 2 { break; }
            let ftype = row[0];
            let src = &row[1..];
            let mut cur = vec![0u8; src.len()];
            for i in 0..src.len() {
                let left = if i > 0 { cur[i - 1] } else { 0 };
                let up = prev.get(i).copied().unwrap_or(0);
                let upleft = if i > 0 { prev.get(i - 1).copied().unwrap_or(0) } else { 0 };
                cur[i] = match ftype {
                    0 => src[i],
                    1 => src[i].wrapping_add(left),
                    2 => src[i].wrapping_add(up),
                    3 => src[i].wrapping_add(((left as u16 + up as u16) / 2) as u8),
                    4 => src[i].wrapping_add(paeth(left, up, upleft)),
                    _ => src[i],
                };
            }
            out.extend_from_slice(&cur);
            if cur.len() == prev.len() { prev.copy_from_slice(&cur); }
        }
        return out;
    }
    data.to_vec()
}

fn hex_u32(s: &str) -> Option<u32> {
    u32::from_str_radix(s.trim(), 16).ok()
}

fn hex_to_string(s: &str) -> String {
    let clean: String = s.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    if clean.len() == 4 {
        if let Ok(u) = u16::from_str_radix(&clean, 16) {
            if let Some(ch) = char::from_u32(u as u32) { return ch.to_string(); }
        }
    }
    let mut u16s = Vec::new();
    let b = clean.as_bytes();
    let mut i = 0;
    while i + 3 < b.len() {
        if let Ok(u) = u16::from_str_radix(&clean[i..i + 4], 16) { u16s.push(u); }
        i += 4;
    }
    if !u16s.is_empty() { return String::from_utf16_lossy(&u16s); }
    if let Ok(v) = u8::from_str_radix(&clean, 16) { return (v as char).to_string(); }
    String::new()
}

fn parse_tounicode_cmap(data: &[u8], cmap: &mut HashMap<Vec<u8>, String>) {
    let s = String::from_utf8_lossy(data);
    // beginbfchar ... endbfchar
    let mut pos = 0;
    while let Some(a) = s[pos..].find("beginbfchar") {
        let start = pos + a + 11;
        let Some(b) = s[start..].find("endbfchar") else { break; };
        let body = &s[start..start + b];
        let mut tokens = body.split('<').skip(1).filter_map(|t| t.split('>').next());
        while let (Some(src), Some(dst)) = (tokens.next(), tokens.next()) {
            let src_bytes = hex_bytes(src);
            if !src_bytes.is_empty() {
                cmap.insert(src_bytes, hex_to_string(dst));
            }
        }
        pos = start + b + 9;
    }
    // beginbfrange ... endbfrange
    pos = 0;
    while let Some(a) = s[pos..].find("beginbfrange") {
        let start = pos + a + 12;
        let Some(b) = s[start..].find("endbfrange") else { break; };
        let body = &s[start..start + b];
        for line in body.lines() {
            let parts: Vec<&str> = line.split('<').skip(1).filter_map(|t| t.split('>').next()).collect();
            if parts.len() >= 3 {
                if let (Some(lo), Some(hi), Some(dst0)) = (hex_u32(parts[0]), hex_u32(parts[1]), hex_u32(parts[2])) {
                    let width = (parts[0].trim().len() / 2).max(1);
                    for code in lo..=hi.min(lo.saturating_add(512)) {
                        let key = if width == 2 {
                            vec![((code >> 8) & 0xff) as u8, (code & 0xff) as u8]
                        } else {
                            vec![(code & 0xff) as u8]
                        };
                        if let Some(ch) = char::from_u32(dst0 + (code - lo)) {
                            cmap.insert(key, ch.to_string());
                        }
                    }
                }
            }
        }
        pos = start + b + 10;
    }
}

fn hex_bytes(s: &str) -> Vec<u8> {
    let mut nibs = Vec::new();
    for b in s.bytes() {
        let v = match b {
            b'0'..=b'9' => b - b'0',
            b'a'..=b'f' => b - b'a' + 10,
            b'A'..=b'F' => b - b'A' + 10,
            _ => continue,
        };
        nibs.push(v);
    }
    if nibs.len() % 2 == 1 { nibs.push(0); }
    nibs.chunks_exact(2).map(|c| (c[0] << 4) | c[1]).collect()
}

fn decode_pdf_bytes_with_cmap(bytes: &[u8], cmap: &HashMap<Vec<u8>, String>) -> String {
    if !cmap.is_empty() {
        let mut out = String::new();
        let mut i = 0;
        let mut matched = false;
        while i < bytes.len() {
            if i + 2 <= bytes.len() {
                if let Some(s) = cmap.get(&bytes[i..i + 2]) {
                    out.push_str(s);
                    i += 2;
                    matched = true;
                    continue;
                }
            }
            if let Some(s) = cmap.get(&bytes[i..i + 1]) {
                out.push_str(s);
                i += 1;
                matched = true;
                continue;
            }
            let b = bytes[i];
            if b == b'\n' || b == b'\r' || b == b'\t' || (0x20..=0x7e).contains(&b) {
                out.push(b as char);
            }
            i += 1;
        }
        if matched { return out; }
    }
    if bytes.len() >= 2 && bytes[0] == 0xfe && bytes[1] == 0xff {
        let u16s: Vec<u16> = bytes[2..].chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
        return String::from_utf16_lossy(&u16s);
    }
    let mut s = String::with_capacity(bytes.len());
    for &b in bytes {
        if b == b'\n' || b == b'\r' || b == b'\t' || (0x20..=0x7e).contains(&b) || b >= 0xa0 {
            s.push(b as char);
        }
    }
    s
}

fn decode_pdf_literal(raw: &[u8], cmap: &HashMap<Vec<u8>, String>) -> String {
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
    decode_pdf_bytes_with_cmap(&bytes, cmap)
}

fn decode_pdf_hex(raw: &[u8], cmap: &HashMap<Vec<u8>, String>) -> String {
    let s = String::from_utf8_lossy(raw);
    decode_pdf_bytes_with_cmap(&hex_bytes(&s), cmap)
}

fn extract_pdf_ops(stream: &[u8], cmap: &HashMap<Vec<u8>, String>, out: &mut String) {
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
            let s = decode_pdf_literal(&stream[start..end], cmap);
            if in_array { arr_buf.push_str(&s); } else { last_str = Some(s); }
        } else if b == b'<' && i + 1 < n && stream[i + 1] != b'<' {
            let start = i + 1;
            i += 1;
            while i < n && stream[i] != b'>' { i += 1; }
            let s = decode_pdf_hex(&stream[start..i], cmap);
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
        } else if in_array && (b == b'-' || b.is_ascii_digit()) {
            // TJ kerning offset: large negative offset (<= -120) represents a word space
            let start = i;
            i += 1;
            while i < n && (stream[i].is_ascii_digit() || stream[i] == b'.') { i += 1; }
            if let Ok(kern) = std::str::from_utf8(&stream[start..i]).unwrap_or("").parse::<f64>() {
                if kern <= -120.0 && !arr_buf.is_empty() && !arr_buf.ends_with(' ') {
                    arr_buf.push(' ');
                }
            }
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
    // Pass 1: decompress all streams (handling FlateDecode + Predictor + ObjStm) and harvest ToUnicode CMaps
    let mut streams: Vec<Vec<u8>> = Vec::new();
    let mut cmap: HashMap<Vec<u8>, String> = HashMap::new();
    let mut pos = 0;
    while let Some(s_idx) = find_bytes(bytes, b"stream", pos) {
        let dict_start = s_idx.saturating_sub(512);
        let dict = &bytes[dict_start..s_idx];
        let is_flate = find_bytes(dict, b"FlateDecode", 0).is_some();
        let is_image = find_bytes(dict, b"/Subtype /Image", 0).is_some()
            || find_bytes(dict, b"/Subtype/Image", 0).is_some();
        let is_objstm = find_bytes(dict, b"/Type /ObjStm", 0).is_some()
            || find_bytes(dict, b"/Type/ObjStm", 0).is_some();
        let predictor = parse_dict_int(dict, b"/Predictor").unwrap_or(1);
        let columns = parse_dict_int(dict, b"/Columns").unwrap_or(1);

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
        let decoded = if is_flate {
            match inflate_zlib(raw) {
                Ok(d) => if predictor >= 2 { unfilter_predictor(&d, predictor, columns) } else { d },
                Err(_) => continue,
            }
        } else {
            raw.to_vec()
        };
        if find_bytes(&decoded, b"beginbfchar", 0).is_some() || find_bytes(&decoded, b"beginbfrange", 0).is_some() {
            parse_tounicode_cmap(&decoded, &mut cmap);
            continue;
        }
        if is_objstm {
            // Unpack /ObjStm: skip index header (/First) and collect embedded object text
            let first = parse_dict_int(dict, b"/First").unwrap_or(0).min(decoded.len());
            streams.push(decoded[first..].to_vec());
        } else {
            streams.push(decoded);
        }
    }

    // Pass 2: extract text operators using harvested CMaps
    let mut out = String::new();
    for st in &streams {
        extract_pdf_ops(st, &cmap, &mut out);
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
    } else if lower_name.ends_with(".docx") || lower_mime.contains("wordprocessingml") {
        extract_docx(bytes)
    } else if lower_name.ends_with(".xlsx") || lower_mime.contains("spreadsheetml") {
        extract_xlsx(bytes)
    } else if lower_name.ends_with(".pptx") || lower_mime.contains("presentationml") {
        extract_pptx(bytes)
    } else if lower_name.ends_with(".odt") || lower_mime.contains("opendocument.text") {
        extract_odt(bytes)
    } else if lower_name.ends_with(".rtf") || lower_mime.contains("rtf") || bytes.starts_with(b"{\\rtf") {
        extract_rtf(bytes)
    } else if lower_name.ends_with(".eml") || lower_mime == "message/rfc822" {
        extract_eml(bytes)
    } else if bytes.starts_with(b"PK\x03\x04") {
        if zip_read_entry(bytes, "word/document.xml").is_ok() { extract_docx(bytes) }
        else if zip_read_entry(bytes, "xl/workbook.xml").is_ok() || zip_read_entry(bytes, "xl/worksheets/sheet1.xml").is_ok() { extract_xlsx(bytes) }
        else if zip_read_entry(bytes, "ppt/slides/slide1.xml").is_ok() { extract_pptx(bytes) }
        else if zip_read_entry(bytes, "content.xml").is_ok() { extract_odt(bytes) }
        else { Err(format!("unsupported ZIP document ({name})")) }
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

    fn make_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut cd = Vec::new();
        for &(name, data) in entries {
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

            cd.extend_from_slice(b"PK\x01\x02");
            cd.extend_from_slice(&20u16.to_le_bytes());
            cd.extend_from_slice(&20u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u32.to_le_bytes());
            cd.extend_from_slice(&0u32.to_le_bytes());
            cd.extend_from_slice(&(data.len() as u32).to_le_bytes());
            cd.extend_from_slice(&(data.len() as u32).to_le_bytes());
            cd.extend_from_slice(&(name.len() as u16).to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u32.to_le_bytes());
            cd.extend_from_slice(&lfh_off.to_le_bytes());
            cd.extend_from_slice(name.as_bytes());
        }
        let cd_off = out.len() as u32;
        out.extend_from_slice(&cd);
        out.extend_from_slice(b"PK\x05\x06");
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(cd.len() as u32).to_le_bytes());
        out.extend_from_slice(&cd_off.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    #[test]
    fn extracts_pdf_with_tounicode_predictor_objstm_and_tj_spacing() {
        // CMap mapping <0001> -> 'H', <0002> -> 'i'
        let cmap = b"1 beginbfchar\n<0001> <0048>\n<0002> <0069>\nendbfchar";
        // Content with TJ kerning (-250 inserts space) + CID hex string
        let content = b"BT [(Hello) -250 (World)] TJ T* <00010002> Tj ET";
        // ObjStm containing extra text
        let objstm = b"10 0 (FromObjStm) Tj";
        let mut pdf = b"%PDF-1.5\n1 0 obj << /Filter /FlateDecode >>\nstream\n".to_vec();
        pdf.extend_from_slice(&stored_zlib(cmap));
        pdf.extend_from_slice(b"\nendstream\nendobj\n2 0 obj << /Filter /FlateDecode >>\nstream\n");
        pdf.extend_from_slice(&stored_zlib(content));
        pdf.extend_from_slice(b"\nendstream\nendobj\n3 0 obj << /Type /ObjStm /First 5 /Filter /FlateDecode >>\nstream\n");
        pdf.extend_from_slice(&stored_zlib(objstm));
        pdf.extend_from_slice(b"\nendstream\nendobj\n%%EOF");
        let txt = extract_document("report.pdf", "application/pdf", &pdf).unwrap();
        assert!(txt.contains("Hello World"), "TJ spacing missing: {txt}");
        assert!(txt.contains("Hi"), "ToUnicode CMap missing: {txt}");
        assert!(txt.contains("FromObjStm"), "ObjStm text missing: {txt}");

        // PNG Sub predictor (type 1) test: [1, 'A', 1] -> ['A', 'B']
        let unfilt = unfilter_predictor(&[1, b'A', 1], 12, 2);
        assert_eq!(unfilt, b"AB");
    }

    #[test]
    fn extracts_docx_xlsx_pptx_odt_rtf_and_eml() {
        let docx = make_zip(&[("word/document.xml", br#"<w:document><w:body><w:p><w:r><w:t>Quote: $1,200</w:t></w:r></w:p></w:body></w:document>"#)]);
        assert_eq!(extract_document("q.docx", "", &docx).unwrap(), "Quote: $1,200");

        let xlsx = make_zip(&[
            ("xl/sharedStrings.xml", br#"<sst><si><t>Item</t></si><si><t>Roof</t></si></sst>"#),
            ("xl/worksheets/sheet1.xml", br#"<worksheet><sheetData><row><c t="s"><v>0</v></c><c><v>500</v></c></row><row><c t="s"><v>1</v></c><c><v>4850</v></c></row></sheetData></worksheet>"#),
        ]);
        let xtxt = extract_document("bid.xlsx", "", &xlsx).unwrap();
        assert!(xtxt.contains("Item\t500") && xtxt.contains("Roof\t4850"), "xlsx: {xtxt}");

        let pptx = make_zip(&[("ppt/slides/slide1.xml", br#"<p:sld><a:p><a:r><a:t>Q4 Plan</a:t></a:r></a:p></p:sld>"#)]);
        assert_eq!(extract_document("deck.pptx", "", &pptx).unwrap(), "Q4 Plan");

        let odt = make_zip(&[("content.xml", br#"<office:document-content><text:p>OpenDoc Invoice</text:p></office:document-content>"#)]);
        assert_eq!(extract_document("note.odt", "", &odt).unwrap(), "OpenDoc Invoice");

        let rtf = br#"{\rtf1\ansi{\fonttbl\f0 Arial;}Hello \b World\b0\par Total: $99}"#;
        assert_eq!(extract_document("memo.rtf", "", rtf).unwrap(), "Hello World\nTotal: $99");

        let eml = b"From: alice@example.com\r\nSubject: Roof Estimate\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\nPrice is =244850.";
        let etxt = extract_document("msg.eml", "message/rfc822", eml).unwrap();
        assert!(etxt.contains("Subject: Roof Estimate") && etxt.contains("Price is $4850."), "eml: {etxt}");
    }

    #[test]
    fn inflates_real_fixed_huffman_deflate() {
        let z = [0x78, 0x9c, 0xf3, 0x48, 0xcd, 0xc9, 0xc9, 0x57, 0x28, 0xcf, 0x2f, 0xca, 0x49, 0x01, 0x00, 0x18, 0xab, 0x04, 0x3d];
        assert_eq!(inflate_zlib(&z).unwrap(), b"Hello world");
    }
}
