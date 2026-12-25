//! 纯 Rust 零拷贝异步 FLV 本地流中继 + 实时码率滑窗统计。
//! 直接挂载在主 Axum 服务 `/stream/{token}.flv` 路径下，支持虎牙 / 斗鱼 / B站自定义请求头与 TLS 适配。

use std::collections::{HashMap, VecDeque};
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

pub struct RelaySession {
    pub upstream: RelayUpstream,
    cancel_tx: watch::Sender<bool>,
    samples: Mutex<VecDeque<(Instant, usize)>>,
}

impl RelaySession {
    pub fn new(upstream: RelayUpstream) -> Self {
        let (cancel_tx, _) = watch::channel(false);
        Self {
            upstream,
            cancel_tx,
            samples: Mutex::new(VecDeque::with_capacity(64)),
        }
    }

    pub fn subscribe_cancel(&self) -> watch::Receiver<bool> {
        self.cancel_tx.subscribe()
    }

    pub fn is_closed(&self) -> bool {
        *self.cancel_tx.borrow()
    }

    pub fn close(&self) {
        let _ = self.cancel_tx.send(true);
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
