//! 虎牙 Tars (JCE) 二进制协议编解码器 + 实时弹幕解包器（纯 Rust 实现）。

use flate2::read::ZlibDecoder;
use std::collections::HashMap;
use std::io::Read;

const TARS_INT1: u8 = 0;
const TARS_INT2: u8 = 1;
const TARS_INT4: u8 = 2;
const TARS_INT8: u8 = 3;
const TARS_FLOAT: u8 = 4;
const TARS_DOUBLE: u8 = 5;
const TARS_STRING1: u8 = 6;
const TARS_STRING4: u8 = 7;
const TARS_MAP: u8 = 8;
const TARS_LIST: u8 = 9;
const TARS_STRUCT_BEGIN: u8 = 10;
const TARS_STRUCT_END: u8 = 11;
const TARS_ZERO_TAG: u8 = 12;
const TARS_SIMPLE_LIST: u8 = 13;

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum TarsValue {
    Int(i64),
    Float(f64),
    String(String),
    Bytes(Vec<u8>),
    List(Vec<TarsValue>),
    Map(Vec<(TarsValue, TarsValue)>),
    Struct(HashMap<u8, TarsValue>),
    None,
}

impl TarsValue {
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            TarsValue::Int(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            TarsValue::String(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn as_bytes(&self) -> Option<&[u8]> {
        match self {
            TarsValue::Bytes(b) => Some(b.as_slice()),
            _ => None,
        }
    }

    pub fn as_list(&self) -> Option<&[TarsValue]> {
        match self {
            TarsValue::List(l) => Some(l.as_slice()),
            _ => None,
        }
    }

    pub fn as_struct(&self) -> Option<&HashMap<u8, TarsValue>> {
        match self {
            TarsValue::Struct(m) => Some(m),
            _ => None,
        }
    }
}

fn write_head(buf: &mut Vec<u8>, tag: u8, typ: u8) {
    if tag < 15 {
        buf.push((tag << 4) | (typ & 0x0F));
    } else {
        buf.push((15 << 4) | (typ & 0x0F));
        buf.push(tag);
    }
}

fn write_int(buf: &mut Vec<u8>, tag: u8, val: i64) {
    if val == 0 {
        write_head(buf, tag, TARS_ZERO_TAG);
    } else if (-128..=127).contains(&val) {
        write_head(buf, tag, TARS_INT1);
        buf.push((val as i8) as u8);
    } else if (-32768..=32767).contains(&val) {
        write_head(buf, tag, TARS_INT2);
        buf.extend_from_slice(&(val as i16).to_be_bytes());
    } else if (-2_147_483_648..=2_147_483_647).contains(&val) {
        write_head(buf, tag, TARS_INT4);
        buf.extend_from_slice(&(val as i32).to_be_bytes());
    } else {
        write_head(buf, tag, TARS_INT8);
        buf.extend_from_slice(&val.to_be_bytes());
    }
}

fn write_string(buf: &mut Vec<u8>, tag: u8, text: &str) {
    let raw = text.as_bytes();
    if raw.len() <= 255 {
        write_head(buf, tag, TARS_STRING1);
        buf.push(raw.len() as u8);
    } else {
        write_head(buf, tag, TARS_STRING4);
        buf.extend_from_slice(&(raw.len() as u32).to_be_bytes());
    }
    buf.extend_from_slice(raw);
}

fn write_bytes(buf: &mut Vec<u8>, tag: u8, data: &[u8]) {
    write_head(buf, tag, TARS_SIMPLE_LIST);
    write_head(buf, 0, TARS_INT1);
    write_int(buf, 0, data.len() as i64);
    buf.extend_from_slice(data);
}

fn write_string_list(buf: &mut Vec<u8>, tag: u8, items: &[String]) {
    write_head(buf, tag, TARS_LIST);
    write_int(buf, 0, items.len() as i64);
    for item in items {
        write_string(buf, 0, item);
    }
}

struct TarsReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> TarsReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn read_u8(&mut self) -> Option<u8> {
        if self.pos >= self.data.len() {
            return None;
        }
        let b = self.data[self.pos];
        self.pos += 1;
        Some(b)
    }

    fn read_slice(&mut self, n: usize) -> Option<&'a [u8]> {
        if self.pos.checked_add(n)? > self.data.len() {
            return None;
        }
        let s = &self.data[self.pos..self.pos + n];
        self.pos += n;
        Some(s)
    }

    fn read_head(&mut self) -> Option<(u8, u8)> {
        let b = self.read_u8()?;
        let typ = b & 0x0F;
        let mut tag = (b >> 4) & 0x0F;
        if tag == 15 {
            tag = self.read_u8()?;
        }
        Some((tag, typ))
    }

    fn read_value(&mut self, typ: u8) -> Option<TarsValue> {
        match typ {
            TARS_ZERO_TAG => Some(TarsValue::Int(0)),
            TARS_INT1 => Some(TarsValue::Int(self.read_u8()? as i8 as i64)),
            TARS_INT2 => {
                let s = self.read_slice(2)?;
                Some(TarsValue::Int(i16::from_be_bytes([s[0], s[1]]) as i64))
            }
            TARS_INT4 => {
                let s = self.read_slice(4)?;
                Some(TarsValue::Int(
                    i32::from_be_bytes([s[0], s[1], s[2], s[3]]) as i64,
                ))
            }
            TARS_INT8 => {
                let s = self.read_slice(8)?;
                Some(TarsValue::Int(i64::from_be_bytes([
                    s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7],
                ])))
            }
            TARS_FLOAT => {
                let s = self.read_slice(4)?;
                Some(TarsValue::Float(
                    f32::from_be_bytes([s[0], s[1], s[2], s[3]]) as f64,
                ))
            }
            TARS_DOUBLE => {
                let s = self.read_slice(8)?;
                Some(TarsValue::Float(f64::from_be_bytes([
                    s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7],
                ])))
            }
            TARS_STRING1 => {
                let n = self.read_u8()? as usize;
                let s = self.read_slice(n)?;
                Some(TarsValue::String(String::from_utf8_lossy(s).into_owned()))
            }
            TARS_STRING4 => {
                let len_bytes = self.read_slice(4)?;
                let n = u32::from_be_bytes([len_bytes[0], len_bytes[1], len_bytes[2], len_bytes[3]])
                    as usize;
                let s = self.read_slice(n)?;
                Some(TarsValue::String(String::from_utf8_lossy(s).into_owned()))
            }
            TARS_SIMPLE_LIST => {
                let _ = self.read_head()?;
                let (_, len_typ) = self.read_head()?;
                let n = self.read_value(len_typ)?.as_i64()?.max(0) as usize;
                let raw = self.read_slice(n)?;
                Some(TarsValue::Bytes(raw.to_vec()))
            }
            TARS_LIST => {
                let (_, len_typ) = self.read_head()?;
                let n = self.read_value(len_typ)?.as_i64()?.max(0) as usize;
                let mut out = Vec::with_capacity(n.min(512));
                for _ in 0..n {
                    let (_, item_typ) = self.read_head()?;
                    out.push(self.read_value(item_typ)?);
                }
                Some(TarsValue::List(out))
            }
            TARS_MAP => {
                let (_, len_typ) = self.read_head()?;
                let n = self.read_value(len_typ)?.as_i64()?.max(0) as usize;
                let mut out = Vec::with_capacity(n.min(256));
                for _ in 0..n {
                    let (_, kt) = self.read_head()?;
                    let k = self.read_value(kt)?;
                    let (_, vt) = self.read_head()?;
                    let v = self.read_value(vt)?;
                    out.push((k, v));
                }
                Some(TarsValue::Map(out))
            }
            TARS_STRUCT_BEGIN => Some(TarsValue::Struct(self.read_struct(true)?)),
            TARS_STRUCT_END => Some(TarsValue::None),
            _ => None,
        }
    }

    fn read_struct(&mut self, until_end: bool) -> Option<HashMap<u8, TarsValue>> {
        let mut fields = HashMap::new();
        while self.pos < self.data.len() {
            let (tag, typ) = self.read_head()?;
            if typ == TARS_STRUCT_END {
                if until_end {
                    break;
                }
                continue;
            }
            let val = self.read_value(typ)?;
            fields.insert(tag, val);
        }
        Some(fields)
    }
}

fn decode_tars(data: &[u8]) -> Option<HashMap<u8, TarsValue>> {
    TarsReader::new(data).read_struct(false)
}

fn maybe_decompress(data: &[u8]) -> Vec<u8> {
    if data.len() >= 2
        && data[0] == 0x78
        && matches!(data[1], 0x01 | 0x5E | 0x9C | 0xDA)
    {
        let mut dec = ZlibDecoder::new(data);
        let mut out = Vec::new();
        if dec.read_to_end(&mut out).is_ok() && !out.is_empty() {
            return out;
        }
    }
    data.to_vec()
}

fn rgb_to_colors(color: i64) -> (String, String) {
    if color <= 0 || color == 0xFFFFFF {
        return ("FFFFFF".to_string(), "#FFFFFF".to_string());
    }
    let r = ((color >> 16) & 0xFF) as u8;
    let g = ((color >> 8) & 0xFF) as u8;
    let b = (color & 0xFF) as u8;
    if (r as u16) + (g as u16) + (b as u16) < 90 {
        return ("FFFFFF".to_string(), "#FFFFFF".to_string());
    }
    (format!("{b:02X}{g:02X}{r:02X}"), format!("#{r:02X}{g:02X}{b:02X}"))
}

pub fn build_join_packet(ayyuid: i64, top_sid: i64, sub_sid: i64) -> Vec<u8> {
    let mut user = Vec::with_capacity(64);
    write_int(&mut user, 0, ayyuid);
    write_int(&mut user, 1, 1); // bAnonymous = true
    write_string(&mut user, 2, "");
    write_string(&mut user, 3, "");
    write_int(&mut user, 4, top_sid);
    write_int(&mut user, 5, sub_sid);
    write_int(&mut user, 6, 0);
    write_int(&mut user, 7, 0);

    let mut cmd = Vec::with_capacity(user.len() + 16);
    write_int(&mut cmd, 0, 1); // EWSCmd_RegisterReq = 1
    write_bytes(&mut cmd, 1, &user);
    cmd
}

pub fn build_register_packet(uid: i64) -> Vec<u8> {
    let mut reg = Vec::with_capacity(64);
    write_string_list(&mut reg, 0, &[format!("live:{uid}"), format!("chat:{uid}")]);
    write_string(&mut reg, 1, "");

    let mut cmd = Vec::with_capacity(reg.len() + 16);
    write_int(&mut cmd, 0, 16);
    write_bytes(&mut cmd, 1, &reg);
    cmd
}

pub fn build_heartbeat_packet() -> Vec<u8> {
    // 虎牙官方完整 Tars 心跳帧 (ABQdAAwsNgBM): cmd=20 + 空 vData + lRequestId=0 + traceId="" + iEncryptType=0
    vec![0x00, 0x14, 0x1D, 0x00, 0x0C, 0x2C, 0x36, 0x00, 0x4C]
}

/// 返回 Vec<(nick, text, ass_bgr_hex, web_rgb_hex)>
pub fn extract_danmaku_from_frame(frame: &[u8]) -> Vec<(String, String, String, String)> {
    let mut results = Vec::new();
    let Some(cmd) = decode_tars(frame) else {
        return results;
    };
    let cmd_type = cmd.get(&0).and_then(|v| v.as_i64()).unwrap_or(0);
    let Some(payload) = cmd.get(&1).and_then(|v| v.as_bytes()) else {
        return results;
    };
    if payload.is_empty() {
        return results;
    }

    let mut msg_entries: Vec<(i64, Vec<u8>)> = Vec::new();
    if cmd_type == 7 {
        if let Some(pm) = decode_tars(payload) {
            if let (Some(uri), Some(raw_bytes)) = (
                pm.get(&1).and_then(|v| v.as_i64()),
                pm.get(&2).and_then(|v| v.as_bytes()),
            ) {
                msg_entries.push((uri, maybe_decompress(raw_bytes)));
            }
        }
    } else if cmd_type == 22 {
        let decomp = maybe_decompress(payload);
        if let Some(pm2) = decode_tars(&decomp) {
            if let Some(items) = pm2.get(&1).and_then(|v| v.as_list()) {
                for item in items {
                    if let Some(st) = item.as_struct() {
                        if let (Some(uri), Some(raw_bytes)) = (
                            st.get(&0).and_then(|v| v.as_i64()),
                            st.get(&1).and_then(|v| v.as_bytes()),
                        ) {
                            msg_entries.push((uri, maybe_decompress(raw_bytes)));
                        }
                    }
                }
            }
        }
    }

    for (uri, msg_bytes) in msg_entries {
        if uri != 1400 {
            continue;
        }
        let Some(mn) = decode_tars(&msg_bytes) else {
            continue;
        };
        let nick = mn
            .get(&0)
            .and_then(|v| v.as_struct())
            .and_then(|u| u.get(&2))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if nick == "系统消息" || nick == "虎牙官方" {
            continue;
        }
        let Some(raw_text) = mn.get(&3).and_then(|v| v.as_str()) else {
            continue;
        };
        let text: String = raw_text
            .chars()
            .map(|c| if matches!(c, '\r' | '\n' | '\t') { ' ' } else { c })
            .collect::<String>()
            .trim()
            .to_string();
        if text.is_empty() {
            continue;
        }
        let raw_color = mn
            .get(&6)
            .and_then(|v| v.as_struct())
            .and_then(|fmt| fmt.get(&0))
            .and_then(|v| v.as_i64())
            .unwrap_or(-1);
        let (ass_bgr, web_rgb) = rgb_to_colors(raw_color);
        results.push((nick, text, ass_bgr, web_rgb));
    }

    results
}
