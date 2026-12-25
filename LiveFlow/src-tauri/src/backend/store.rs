//! 持久化配置与收藏存储（%APPDATA%\Velo\，自动兼容迁移旧版 LiveFlow 数据）
//! 以及内置 runtime_assets（.vpy / .glsl / .lua）自动释放，使 Velo.exe 完全脱离外部脚本目录独立运行。

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use super::models::{AppConfig, FavoriteRoom};

const ASSET_DRBA_VPY: &str = include_str!("../../../backend/runtime_assets/drba_live.vpy");
const ASSET_RIFE_VPY: &str = include_str!("../../../backend/runtime_assets/rife_live.vpy");
const ASSET_MVT_VPY: &str = include_str!("../../../backend/runtime_assets/mvt_live.vpy");
const ASSET_RCAS_GLSL: &str = include_str!("../../../backend/runtime_assets/cs_rcas.glsl");
const ASSET_DANMAKU_LUA: &str = include_str!("../../../backend/runtime_assets/huya_danmaku.lua");
const ASSET_BRIDGE_LUA: &str = include_str!("../../../backend/runtime_assets/live_bridge.lua");

#[derive(Debug, Clone)]
pub struct RuntimeAssets {
    pub drba_vpy: PathBuf,
    pub rife_vpy: PathBuf,
    pub mvt_vpy: PathBuf,
    pub rcas_glsl: PathBuf,
    pub danmaku_lua: PathBuf,
    pub bridge_lua: PathBuf,
}

fn now_epoch_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}

pub fn resolve_data_dir() -> PathBuf {
    let mut candidates: Vec<PathBuf> = Vec::new();
    for env_key in ["VELO_DATA_DIR", "LIVEFLOW_DATA_DIR"] {
        if let Ok(val) = std::env::var(env_key) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                candidates.push(PathBuf::from(trimmed));
            }
        }
    }

    if let Ok(appdata) = std::env::var("APPDATA") {
        let velo_dir = PathBuf::from(&appdata).join("Velo");
        let legacy_dir = PathBuf::from(&appdata).join("LiveFlow");
        if !velo_dir.exists() && legacy_dir.exists() {
            let _ = fs::create_dir_all(&velo_dir);
            for fname in ["config.json", "favorites.json"] {
                let src = legacy_dir.join(fname);
                let dst = velo_dir.join(fname);
                if src.exists() && !dst.exists() {
                    let _ = fs::copy(&src, &dst);
                }
            }
        }
        candidates.push(velo_dir);
    }

    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("data"));
        }
    }

    for base in candidates {
        if fs::create_dir_all(&base).is_ok() {
            return base;
        }
    }
    std::env::temp_dir().join("Velo")
}

fn write_asset_if_changed(path: &Path, content: &str) {
    if let Ok(existing) = fs::read_to_string(path) {
        if existing == content {
            return;
        }
    }
    let _ = fs::write(path, content.as_bytes());
}

pub fn ensure_runtime_assets(data_dir: &Path) -> RuntimeAssets {
    let dir = data_dir.join("runtime_assets");
    let _ = fs::create_dir_all(&dir);

    let drba_vpy = dir.join("drba_live.vpy");
    let rife_vpy = dir.join("rife_live.vpy");
    let mvt_vpy = dir.join("mvt_live.vpy");
    let rcas_glsl = dir.join("cs_rcas.glsl");
    let danmaku_lua = dir.join("huya_danmaku.lua");
    let bridge_lua = dir.join("live_bridge.lua");

    write_asset_if_changed(&drba_vpy, ASSET_DRBA_VPY);
    write_asset_if_changed(&rife_vpy, ASSET_RIFE_VPY);
    write_asset_if_changed(&mvt_vpy, ASSET_MVT_VPY);
    write_asset_if_changed(&rcas_glsl, ASSET_RCAS_GLSL);
    write_asset_if_changed(&danmaku_lua, ASSET_DANMAKU_LUA);
    write_asset_if_changed(&bridge_lua, ASSET_BRIDGE_LUA);

    RuntimeAssets {
        drba_vpy,
        rife_vpy,
        mvt_vpy,
        rcas_glsl,
        danmaku_lua,
        bridge_lua,
    }
}

pub struct LocalStore {
    #[allow(dead_code)]
    pub data_dir: PathBuf,
    pub assets: RuntimeAssets,
    config_file: PathBuf,
    favorites_file: PathBuf,
    config: Mutex<AppConfig>,
    favorites: Mutex<Vec<FavoriteRoom>>,
}

impl LocalStore {
    pub fn new() -> Self {
        let data_dir = resolve_data_dir();
        let assets = ensure_runtime_assets(&data_dir);
        let config_file = data_dir.join("config.json");
        let favorites_file = data_dir.join("favorites.json");

        let cfg = Self::load_config(&config_file);
        let favs = Self::load_favorites(&favorites_file);

        Self {
            data_dir,
            assets,
            config_file,
            favorites_file,
            config: Mutex::new(cfg),
            favorites: Mutex::new(favs),
        }
    }

    fn write_json_atomic<T: serde::Serialize>(path: &Path, payload: &T) {
        if let Ok(text) = serde_json::to_string_pretty(payload) {
            let tmp = path.with_extension("tmp");
            if fs::write(&tmp, text.as_bytes()).is_ok() {
                let _ = fs::rename(&tmp, path);
            }
        }
    }

    fn load_config(path: &Path) -> AppConfig {
        if path.exists() {
            if let Ok(raw) = fs::read_to_string(path) {
                if let Ok(mut cfg) = serde_json::from_str::<AppConfig>(&raw) {
                    cfg.sanitize();
                    return cfg;
                }
            }
        }
        let cfg = AppConfig::default();
        Self::write_json_atomic(path, &cfg);
        cfg
    }

    fn load_favorites(path: &Path) -> Vec<FavoriteRoom> {
        if path.exists() {
            if let Ok(raw) = fs::read_to_string(path) {
                if let Ok(mut favs) = serde_json::from_str::<Vec<FavoriteRoom>>(&raw) {
                    for f in &mut favs {
                        f.live_info = None;
                    }
                    return favs;
                }
            }
        }
        let defaults: Vec<FavoriteRoom> = Vec::new();
        Self::write_json_atomic(path, &defaults);
        defaults
    }

    pub fn get_config(&self) -> AppConfig {
        self.config
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn save_config(&self, mut cfg: AppConfig) -> AppConfig {
        cfg.sanitize();
        if let Ok(mut guard) = self.config.lock() {
            *guard = cfg.clone();
            Self::write_json_atomic(&self.config_file, &cfg);
        }
        cfg
    }

    pub fn list_favorites(&self) -> Vec<FavoriteRoom> {
        self.favorites
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn upsert_favorite(&self, mut fav: FavoriteRoom) -> Vec<FavoriteRoom> {
        fav.live_info = None;
        if fav.added_at <= 0.0 {
            fav.added_at = now_epoch_secs();
        }
        if let Ok(mut guard) = self.favorites.lock() {
            if let Some(existing) = guard
                .iter_mut()
                .find(|x| x.platform == fav.platform && x.room_id == fav.room_id)
            {
                fav.added_at = existing.added_at;
                *existing = fav;
            } else {
                guard.insert(0, fav);
            }
            Self::write_json_atomic(&self.favorites_file, &*guard);
            return guard.clone();
        }
        Vec::new()
    }

    pub fn remove_favorite(&self, platform: &str, room_id: &str) -> Vec<FavoriteRoom> {
        if let Ok(mut guard) = self.favorites.lock() {
            guard.retain(|x| !(x.platform == platform && x.room_id == room_id));
            Self::write_json_atomic(&self.favorites_file, &*guard);
            return guard.clone();
        }
        Vec::new()
    }
}
