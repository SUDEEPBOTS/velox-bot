//! Live Velox API `/health` monitor with short RAM cache + Axum bot health server.

use axum::{routing::get, Json, Router};
use reqwest::Client;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::RwLock;

#[allow(dead_code)]
#[derive(Debug, Clone, Default)]
pub struct ApiHealth {
    pub online: bool,
    pub latency_ms: u128,
    pub engine: String,
    pub runtime: String,
    pub uptime_sec: u64,
    pub cipher_ready: bool,
    pub cookies_loaded: bool,
    pub search_cache_entries: u64,
    pub resolve_cache_entries: u64,
}

#[derive(Deserialize)]
struct RawHealth {
    #[serde(default)]
    status: String,
    #[serde(default)]
    engine: String,
    #[serde(default)]
    runtime: String,
    #[serde(default)]
    uptime_sec: u64,
    #[serde(default)]
    cipher_ready: bool,
    #[serde(default)]
    cookies_loaded: bool,
    #[serde(default)]
    search_cache_entries: u64,
    #[serde(default)]
    resolve_cache_entries: u64,
}

#[derive(Clone)]
pub struct HealthProbe {
    http: Client,
    url: String,
    cache: Arc<RwLock<Option<(ApiHealth, Instant)>>>,
}

impl HealthProbe {
    pub fn new(base_url: &str) -> Self {
        Self {
            http: Client::builder()
                .timeout(Duration::from_secs(5))
                .tcp_nodelay(true)
                .build()
                .expect("reqwest health client"),
            url: format!("{}/health", base_url.trim_end_matches('/')),
            cache: Arc::new(RwLock::new(None)),
        }
    }

    pub async fn fetch(&self, force: bool) -> ApiHealth {
        if !force {
            if let Some((snap, at)) = self.cache.read().await.as_ref() {
                if at.elapsed() < Duration::from_secs(15) {
                    return snap.clone();
                }
            }
        }
        let t0 = Instant::now();
        let snap = match self.http.get(&self.url).send().await {
            Ok(resp) if resp.status().is_success() => {
                let lat = t0.elapsed().as_millis();
                match resp.json::<RawHealth>().await {
                    Ok(raw) => ApiHealth {
                        online: raw.status.eq_ignore_ascii_case("running") || raw.uptime_sec > 0,
                        latency_ms: lat,
                        engine: raw.engine,
                        runtime: raw.runtime,
                        uptime_sec: raw.uptime_sec,
                        cipher_ready: raw.cipher_ready,
                        cookies_loaded: raw.cookies_loaded,
                        search_cache_entries: raw.search_cache_entries,
                        resolve_cache_entries: raw.resolve_cache_entries,
                    },
                    Err(_) => ApiHealth {
                        online: true,
                        latency_ms: lat,
                        ..Default::default()
                    },
                }
            }
            _ => ApiHealth {
                online: false,
                latency_ms: t0.elapsed().as_millis(),
                ..Default::default()
            },
        };
        *self.cache.write().await = Some((snap.clone(), Instant::now()));
        snap
    }
}

pub fn process_ram_mb() -> u64 {
    // Linux `/proc/self/statm` field 2 is resident pages (usually 4 KiB).
    if let Ok(raw) = std::fs::read_to_string("/proc/self/statm") {
        if let Some(rss_pages) = raw.split_whitespace().nth(1).and_then(|s| s.parse::<u64>().ok()) {
            return (rss_pages * 4096) / (1024 * 1024);
        }
    }
    0
}

pub async fn serve_health(port: u16, started_at: Instant, d1_connected: bool) -> anyhow::Result<()> {
    let app = Router::new().route(
        "/health",
        get(move || async move {
            Json::<Value>(json!({
                "ok": true,
                "service": "velox-bot",
                "version": env!("CARGO_PKG_VERSION"),
                "uptime_sec": started_at.elapsed().as_secs(),
                "d1_connected": d1_connected,
            }))
        }),
    );
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port)).await?;
    axum::serve(listener, app).await?;
    Ok(())
}
