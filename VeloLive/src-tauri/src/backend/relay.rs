//! 纯 Rust 零拷贝异步 FLV 本地流中继 + 实时码率滑窗统计 + 内置零转码无损 FLV 录屏器。
//! 直接挂载在主 Axum 服务 `/stream/{token}.flv` 路径下，支持虎牙 / 斗鱼 / B站自定义请求头与 TLS 适配。

use std::collections::{HashMap, VecDeque};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::sync::watch;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct RelayUpstream {
    pub url: String,
    pub platform: String,
    pub referer: String,
    pub origin: Option<String>,
    pub cookie: Option<String>,
    pub relaxed_tls: bool,
}

impl RelayUpstream {
    pub fn huya(url: String) -> Self {
        Self {
            url,
            platform: "huya".to_string(),
            referer: "https://www.huya.com/".to_string(),
            origin: Some("https://www.huya.com".to_string()),
            cookie: None,
            // 虎牙 TX 等线路常 302 跳转至 IPv6 边缘节点（如 *.bytefcdnrd.com），证书 CN 仍为原域名，
            // 需放宽边缘节点主机名校验避免 TLS 握手报错
            relaxed_tls: true,
        }
    }

    pub fn douyu(url: String) -> Self {
        Self {
            url,
            platform: "douyu".to_string(),
            referer: "https://www.douyu.com/".to_string(),
            origin: Some("https://www.douyu.com".to_string()),
            cookie: None,
            relaxed_tls: true,
        }
    }

    pub fn bilibili(url: String, cookie: Option<String>) -> Self {
        Self {
            url,
            platform: "bilibili".to_string(),
            referer: "https://live.bilibili.com/".to_string(),
            origin: Some("https://live.bilibili.com".to_string()),
            cookie: cookie.filter(|s| !s.trim().is_empty()),
            relaxed_tls: false,
        }
    }
}

// ---------- 纯 Rust 无损 FLV 实时录屏状态机 ----------

struct ActiveFlvWriter {
    path: PathBuf,
    writer: BufWriter<File>,
    waiting_keyframe: bool,
    base_ts: Option<u32>,
    bytes_written: u64,
    media_tags_written: u64,
}

struct FlvStreamTap {
    buf: Vec<u8>,
    parsed_header: bool,
    is_flv: bool,
    meta_tag: Option<Vec<u8>>,
    video_seq_tag: Option<Vec<u8>>,
    audio_seq_tag: Option<Vec<u8>>,
    active: Option<ActiveFlvWriter>,
}

const FLV_HEADER_13: [u8; 13] = [
    b'F', b'L', b'V', 0x01, 0x05, 0x00, 0x00, 0x00, 0x09, 0x00, 0x00, 0x00, 0x00,
];

fn read_tag_timestamp(tag: &[u8]) -> u32 {
    let lower = ((tag[4] as u32) << 16) | ((tag[5] as u32) << 8) | (tag[6] as u32);
    let upper = (tag[7] as u32) << 24;
    upper | lower
}

fn write_tag_timestamp(tag: &mut [u8], ts: u32) {
    tag[4] = ((ts >> 16) & 0xFF) as u8;
    tag[5] = ((ts >> 8) & 0xFF) as u8;
    tag[6] = (ts & 0xFF) as u8;
    tag[7] = ((ts >> 24) & 0xFF) as u8;
}

fn is_video_seq_header(payload: &[u8]) -> bool {
    if payload.len() < 2 {
        return false;
    }
    let b0 = payload[0];
    if (b0 & 0x80) != 0 {
        // Enhanced RTMP (HEVC / AV1): PacketType == 0 (SequenceStart)
        (b0 & 0x0F) == 0
    } else {
        let codec_id = b0 & 0x0F;
        // AVC (7) 或非标 HEVC (12): AVCPacketType == 0
        (codec_id == 7 || codec_id == 12) && payload[1] == 0
    }
}

fn is_video_keyframe(payload: &[u8]) -> bool {
    if payload.is_empty() || is_video_seq_header(payload) {
        return false;
    }
    let b0 = payload[0];
    if (b0 & 0x80) != 0 {
        let frame_type = (b0 >> 4) & 0x07;
        frame_type == 1
    } else {
        let frame_type = (b0 >> 4) & 0x0F;
        frame_type == 1
    }
}

fn is_audio_seq_header(payload: &[u8]) -> bool {
    if payload.len() < 2 {
        return false;
    }
    let sound_format = (payload[0] >> 4) & 0x0F;
    sound_format == 10 && payload[1] == 0
}

impl FlvStreamTap {
    fn new() -> Self {
        Self {
            buf: Vec::with_capacity(64 * 1024),
            parsed_header: false,
            is_flv: false,
            meta_tag: None,
            video_seq_tag: None,
            audio_seq_tag: None,
            active: None,
        }
    }

    fn start_recording(&mut self, path: PathBuf) -> Result<(), String> {
        if self.active.is_some() {
            return Err("当前已经在录屏中".to_string());
        }
        let file = File::create(&path)
            .map_err(|e| format!("创建录屏文件 {} 失败: {e}", path.display()))?;
        let mut writer = BufWriter::with_capacity(256 * 1024, file);
        writer
            .write_all(&FLV_HEADER_13)
            .map_err(|e| format!("写入 FLV 文件头失败: {e}"))?;
        let mut bytes_written = FLV_HEADER_13.len() as u64;

        for hdr_tag in [
            self.meta_tag.as_ref(),
            self.video_seq_tag.as_ref(),
            self.audio_seq_tag.as_ref(),
        ]
        .into_iter()
        .flatten()
        {
            writer
                .write_all(hdr_tag)
                .map_err(|e| format!("写入 FLV 序列头失败: {e}"))?;
            bytes_written += hdr_tag.len() as u64;
        }
        let _ = writer.flush();

        self.active = Some(ActiveFlvWriter {
            path,
            writer,
            waiting_keyframe: true,
            base_ts: None,
            bytes_written,
            media_tags_written: 0,
        });
        Ok(())
    }

    fn stop_recording(&mut self) -> Option<(PathBuf, u64, u64)> {
        let mut rec = self.active.take()?;
        let _ = rec.writer.flush();
        let disk_size = std::fs::metadata(&rec.path)
            .map(|m| m.len())
            .unwrap_or(rec.bytes_written);
        Some((rec.path, disk_size, rec.media_tags_written))
    }

    fn active_path(&self) -> Option<String> {
        self.active.as_ref().map(|a| a.path.display().to_string())
    }

    fn feed(&mut self, chunk: &[u8]) {
        if chunk.is_empty() {
            return;
        }
        if !self.parsed_header {
            self.buf.extend_from_slice(chunk);
            if self.buf.len() < 13 {
                return;
            }
            if &self.buf[0..3] == b"FLV" {
                let data_offset = u32::from_be_bytes([
                    self.buf[5],
                    self.buf[6],
                    self.buf[7],
                    self.buf[8],
                ]) as usize;
                let header_total = data_offset.max(9) + 4;
                if self.buf.len() < header_total {
                    return;
                }
                self.buf.drain(0..header_total);
                self.parsed_header = true;
                self.is_flv = true;
            } else {
                self.parsed_header = true;
                self.is_flv = false;
                self.buf.clear();
                return;
            }
        } else if !self.is_flv {
            return;
        } else {
            self.buf.extend_from_slice(chunk);
        }

        // 逐个解析完整 FLV Tag（11 字节头 + data_size 负载 + 4 字节 prev_tag_size）
        let mut cursor = 0usize;
        while self.buf.len().saturating_sub(cursor) >= 15 {
            let tag_type = self.buf[cursor];
            let data_size = ((self.buf[cursor + 1] as usize) << 16)
                | ((self.buf[cursor + 2] as usize) << 8)
                | (self.buf[cursor + 3] as usize);
            let total_len = 11 + data_size + 4;

            // 防御异常损坏流导致内存暴涨（单个 tag > 16MB 丢弃同步）
            if data_size > 16 * 1024 * 1024 || !matches!(tag_type, 8 | 9 | 18) {
                self.buf.clear();
                return;
            }
            if self.buf.len() - cursor < total_len {
                break;
            }

            let tag_slice = &self.buf[cursor..cursor + total_len];
            let payload = &tag_slice[11..11 + data_size];

            let mut is_seq_or_meta = false;
            if tag_type == 18 {
                let mut cloned = tag_slice.to_vec();
                write_tag_timestamp(&mut cloned, 0);
                self.meta_tag = Some(cloned);
                is_seq_or_meta = true;
            } else if tag_type == 9 && is_video_seq_header(payload) {
                let mut cloned = tag_slice.to_vec();
                write_tag_timestamp(&mut cloned, 0);
                self.video_seq_tag = Some(cloned);
                is_seq_or_meta = true;
            } else if tag_type == 8 && is_audio_seq_header(payload) {
                let mut cloned = tag_slice.to_vec();
                write_tag_timestamp(&mut cloned, 0);
                self.audio_seq_tag = Some(cloned);
                is_seq_or_meta = true;
            }

            if let Some(ref mut rec) = self.active {
                if is_seq_or_meta {
                    // 录制途中若上游下发了新的序列头（例如编码参数变动），按当前偏移时间戳同步写入
                    let rel_ts = rec
                        .base_ts
                        .map(|b| read_tag_timestamp(tag_slice).saturating_sub(b))
                        .unwrap_or(0);
                    let mut out_tag = tag_slice.to_vec();
                    write_tag_timestamp(&mut out_tag, rel_ts);
                    if rec.writer.write_all(&out_tag).is_ok() {
                        rec.bytes_written += out_tag.len() as u64;
                    }
                } else {
                    if rec.waiting_keyframe {
                        if tag_type == 9 && is_video_keyframe(payload) {
                            rec.waiting_keyframe = false;
                            rec.base_ts = Some(read_tag_timestamp(tag_slice));
                        }
                    }
                    if !rec.waiting_keyframe {
                        let raw_ts = read_tag_timestamp(tag_slice);
                        let base = rec.base_ts.unwrap_or(raw_ts);
                        let rel_ts = raw_ts.saturating_sub(base);
                        let mut out_tag = tag_slice.to_vec();
                        write_tag_timestamp(&mut out_tag, rel_ts);
                        if rec.writer.write_all(&out_tag).is_ok() {
                            rec.bytes_written += out_tag.len() as u64;
                            rec.media_tags_written += 1;
                            if rec.media_tags_written % 60 == 0 {
                                let _ = rec.writer.flush();
                            }
                        }
                    }
                }
            }

            cursor += total_len;
        }

        if cursor > 0 {
            self.buf.drain(0..cursor);
        }
    }
}

pub struct RelaySession {
    pub upstream: RelayUpstream,
    cancel_tx: watch::Sender<bool>,
    samples: Mutex<VecDeque<(Instant, usize)>>,
    flv_tap: Mutex<FlvStreamTap>,
}

impl RelaySession {
    pub fn new(upstream: RelayUpstream) -> Self {
        let (cancel_tx, _) = watch::channel(false);
        Self {
            upstream,
            cancel_tx,
            samples: Mutex::new(VecDeque::with_capacity(64)),
            flv_tap: Mutex::new(FlvStreamTap::new()),
        }
    }

    pub fn subscribe_cancel(&self) -> watch::Receiver<bool> {
        self.cancel_tx.subscribe()
    }

    pub fn is_closed(&self) -> bool {
        *self.cancel_tx.borrow()
    }

    pub fn close(&self) {
        let _ = self.stop_recording();
        let _ = self.cancel_tx.send(true);
    }

    pub fn start_recording(&self, path: &Path) -> Result<(), String> {
        let mut guard = self
            .flv_tap
            .lock()
            .map_err(|_| "录屏状态锁异常".to_string())?;
        guard.start_recording(path.to_path_buf())
    }

    pub fn stop_recording(&self) -> Option<(PathBuf, u64, u64)> {
        let mut guard = self.flv_tap.lock().ok()?;
        guard.stop_recording()
    }

    pub fn active_recording_path(&self) -> Option<String> {
        self.flv_tap.lock().ok()?.active_path()
    }

    pub fn record_chunk(&self, bytes: &[u8]) {
        self.record_bytes(bytes.len());
        if let Ok(mut guard) = self.flv_tap.lock() {
            guard.feed(bytes);
        }
    }

    pub fn record_bytes(&self, n: usize) {
        let now = Instant::now();
        if let Ok(mut guard) = self.samples.lock() {
            guard.push_back((now, n));
            let cutoff = now.checked_sub(Duration::from_millis(2500));
            if let Some(c) = cutoff {
                while let Some((t, _)) = guard.front() {
                    if *t < c {
                        guard.pop_front();
                    } else {
                        break;
                    }
                }
            }
        }
    }

    pub fn get_bitrate_mbps(&self) -> f64 {
        let now = Instant::now();
        let Ok(mut guard) = self.samples.lock() else {
            return 0.0;
        };
        if let Some(c) = now.checked_sub(Duration::from_millis(2500)) {
            while let Some((t, _)) = guard.front() {
                if *t < c {
                    guard.pop_front();
                } else {
                    break;
                }
            }
        }
        let Some((first_ts, _)) = guard.front() else {
            return 0.0;
        };
        let total_bytes: usize = guard.iter().map(|(_, b)| *b).sum();
        let span = now.duration_since(*first_ts).as_secs_f64().max(0.5);
        let mbps = (total_bytes as f64 * 8.0) / span / 1_000_000.0;
        (mbps * 100.0).round() / 100.0
    }
}

pub struct StreamRelayHub {
    sessions: Mutex<HashMap<String, Arc<RelaySession>>>,
}

impl StreamRelayHub {
    pub fn new() -> Self {
        Self {
            sessions: Mutex::new(HashMap::new()),
        }
    }

    pub fn register(&self, upstream: RelayUpstream, port: u16) -> (String, String, Arc<RelaySession>) {
        let token = Uuid::new_v4().simple().to_string();
        let sess = Arc::new(RelaySession::new(upstream));
        if let Ok(mut guard) = self.sessions.lock() {
            guard.insert(token.clone(), Arc::clone(&sess));
        }
        let local_url = format!("http://127.0.0.1:{port}/stream/{token}.flv");
        (token, local_url, sess)
    }

    pub fn get(&self, token: &str) -> Option<Arc<RelaySession>> {
        self.sessions.lock().ok()?.get(token).cloned()
    }

    pub fn close_session(&self, token: Option<&str>) {
        let Some(tok) = token else {
            return;
        };
        let removed = self.sessions.lock().ok().and_then(|mut g| g.remove(tok));
        if let Some(s) = removed {
            s.close();
        }
    }

    pub fn shutdown_all(&self) {
        let all: Vec<Arc<RelaySession>> = self
            .sessions
            .lock()
            .map(|mut g| g.drain().map(|(_, v)| v).collect())
            .unwrap_or_default();
        for s in all {
            s.close();
        }
    }
}
