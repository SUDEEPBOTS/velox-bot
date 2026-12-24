//! Direct Cloudflare D1 (`KEYS_DB`) client matching `velox.yukiapi.site`'s exact schema.
//!
//! Uses parameterized SQL against `https://api.cloudflare.com/client/v4/accounts/{id}/d1/database/{db}/query`.
//! Never stores plaintext API keys in the database — only `key_hash` (lowercase SHA-256 hex)
//! and masked `key_prefix` (`vx_live_xxxxxx...yyyy`). Raw keys are shown once on create/rotate.
//!
//! When Cloudflare D1 credentials are omitted (local dev/tests), falls back cleanly to an
//! in-memory store with the exact same interface.

use crate::config::{find_plan, AppConfig, EmojiMode};
use anyhow::{anyhow, Result};
use chrono::Utc;
use dashmap::DashMap;
use rand::RngCore;
use reqwest::Client;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::sync::Arc;
use tracing::{info, warn};

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct BotUserRecord {
    pub user_id: i64,
    pub username: String,
    pub first_name: String,
    pub key_id: Option<i64>,
    pub key_prefix: String,
    pub key_hash: String,
    pub plan: String,
    pub channel_joined: bool,
    pub has_key: bool,
    pub expires_at: Option<i64>,
    pub emoji_mode: EmojiMode,
    pub ip_whitelist: String,
    pub renew_notify: bool,
    pub quota_notify: bool,
    pub renew_notified_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct ApiKeyRecord {
    pub id: i64,
    pub key_hash: String,
    pub key_prefix: String,
    pub label: String,
    pub tier: String,
    pub rpm_limit: u64,
    pub daily_limit: u64,
    pub request_count: u64,
    pub status: String,
    pub created_at: i64,
    pub last_used_at: Option<i64>,
}

#[derive(Debug, Clone, Default)]
pub struct AdminStats {
    pub total_keys: u64,
    pub active_keys: u64,
    pub revoked_keys: u64,
    pub total_requests: u64,
    pub total_bot_users: u64,
    pub d1_connected: bool,
    pub maintenance: bool,
    pub recent_keys: Vec<ApiKeyRecord>,
}

#[derive(Debug, Clone)]
pub struct GeneratedKey {
    pub raw_key: String,
    pub key_hash: String,
    pub key_prefix: String,
}

/// Generate a live Velox API key (`vx_live_<48 hex chars>`), matching `tubev3-edge`.
pub fn generate_api_key() -> GeneratedKey {
    let mut bytes = [0u8; 24];
    rand::thread_rng().fill_bytes(&mut bytes);
    let raw_key = format!("vx_live_{}", hex::encode(bytes));
    let key_hash = sha256_hex(&raw_key);
    let key_prefix = format!("{}...{}", &raw_key[..14], &raw_key[raw_key.len() - 4..]);
    GeneratedKey {
        raw_key,
        key_hash,
        key_prefix,
    }
}

pub fn sha256_hex(input: &str) -> String {
    let mut h = Sha256::new();
    h.update(input.as_bytes());
    hex::encode(h.finalize())
}

pub fn unix_now() -> i64 {
    Utc::now().timestamp()
}

#[derive(Clone)]
pub struct Store {
    inner: StoreBackend,
}

#[derive(Clone)]
enum StoreBackend {
    D1(D1Client),
    Memory(MemStore),
}

#[derive(Clone)]
enum CfAuth {
    Bearer(String),
    GlobalKey { email: String, key: String },
}

#[derive(Clone)]
struct D1Client {
    http: Client,
    endpoint: String,
    auth: CfAuth,
}

#[derive(Clone, Default)]
struct MemStore {
    users: Arc<DashMap<i64, BotUserRecord>>,
    keys: Arc<DashMap<String, ApiKeyRecord>>,
    config: Arc<DashMap<String, String>>,
    next_id: Arc<std::sync::atomic::AtomicI64>,
}

#[derive(Deserialize)]
struct D1Envelope {
    success: bool,
    #[serde(default)]
    result: Vec<D1QueryResult>,
    #[serde(default)]
    errors: Vec<Value>,
}

#[derive(Deserialize)]
struct D1QueryResult {
    #[serde(default)]
    results: Vec<Value>,
}

impl D1Client {
    async fn query(&self, sql: &str, params: Vec<Value>) -> Result<Vec<Value>> {
        let mut req = self
            .http
            .post(&self.endpoint)
            .json(&json!({ "sql": sql, "params": params }));
        req = match &self.auth {
            CfAuth::Bearer(tok) => req.bearer_auth(tok),
            CfAuth::GlobalKey { email, key } => req
                .header("X-Auth-Email", email)
                .header("X-Auth-Key", key),
        };
        let resp = req.send().await?;
        let status = resp.status();
        let body: D1Envelope = resp.json().await?;
        if !status.is_success() || !body.success {
            return Err(anyhow!("D1 error ({status}): {:?}", body.errors));
        }
        Ok(body
            .result
            .into_iter()
            .next()
            .map(|r| r.results)
            .unwrap_or_default())
    }
}

impl Store {
    pub async fn init(cfg: &AppConfig) -> Self {
        if cfg.d1_enabled() {
            let acct = cfg.cf_account_id.clone().unwrap();
            let db_id = cfg.cf_d1_database_id.clone().unwrap();
            let auth = if let Some(tok) = cfg.cf_api_token.clone() {
                CfAuth::Bearer(tok)
            } else {
                CfAuth::GlobalKey {
                    email: cfg.cf_auth_email.clone().unwrap(),
                    key: cfg.cf_auth_key.clone().unwrap(),
                }
            };
            let http = Client::builder()
                .timeout(std::time::Duration::from_secs(12))
                .tcp_nodelay(true)
                .build()
                .expect("reqwest d1 client");
            let d1 = D1Client {
                http,
                endpoint: format!(
                    "https://api.cloudflare.com/client/v4/accounts/{acct}/d1/database/{db_id}/query"
                ),
                auth,
            };
            let store = Self {
                inner: StoreBackend::D1(d1),
            };
            match store.ensure_schema().await {
                Ok(()) => info!("Connected to Cloudflare D1 KEYS_DB ({db_id})"),
                Err(e) => warn!("D1 schema init warning: {e}"),
            }
            store
        } else {
            warn!("CF_ACCOUNT_ID / CF_D1_DATABASE_ID / CF auth not set — running in-memory store");
            Self {
                inner: StoreBackend::Memory(MemStore {
                    next_id: Arc::new(std::sync::atomic::AtomicI64::new(1)),
                    ..Default::default()
                }),
            }
        }
    }

    pub fn is_d1(&self) -> bool {
        matches!(self.inner, StoreBackend::D1(_))
    }

    async fn ensure_schema(&self) -> Result<()> {
        let StoreBackend::D1(d1) = &self.inner else {
            return Ok(());
        };
        d1.query(
            "CREATE TABLE IF NOT EXISTS api_keys (
               id INTEGER PRIMARY KEY AUTOINCREMENT,
               key_hash TEXT NOT NULL UNIQUE,
               key_prefix TEXT NOT NULL,
               label TEXT NOT NULL,
               tier TEXT NOT NULL DEFAULT 'free',
               rpm_limit INTEGER NOT NULL DEFAULT 20,
               daily_limit INTEGER NOT NULL DEFAULT 750,
               request_count INTEGER NOT NULL DEFAULT 0,
               status TEXT NOT NULL DEFAULT 'active',
               created_at INTEGER NOT NULL,
               last_used_at INTEGER
             );",
            vec![],
        )
        .await?;
        d1.query(
            "CREATE TABLE IF NOT EXISTS bot_users (
               user_id INTEGER PRIMARY KEY,
               username TEXT NOT NULL DEFAULT '',
               first_name TEXT NOT NULL DEFAULT '',
               key_id INTEGER,
               key_prefix TEXT NOT NULL DEFAULT '',
               key_hash TEXT NOT NULL DEFAULT '',
               plan TEXT NOT NULL DEFAULT 'free',
               channel_joined INTEGER NOT NULL DEFAULT 0,
               has_key INTEGER NOT NULL DEFAULT 0,
               expires_at INTEGER,
               emoji_mode TEXT NOT NULL DEFAULT 'premium',
               ip_whitelist TEXT NOT NULL DEFAULT '',
               renew_notify INTEGER NOT NULL DEFAULT 1,
               quota_notify INTEGER NOT NULL DEFAULT 1,
               renew_notified_at INTEGER,
               created_at INTEGER NOT NULL,
               updated_at INTEGER NOT NULL
             );",
            vec![],
        )
        .await?;
        // Safe idempotent migrations for existing D1 deployments.
        for alter in [
            "ALTER TABLE bot_users ADD COLUMN ip_whitelist TEXT NOT NULL DEFAULT '';",
            "ALTER TABLE bot_users ADD COLUMN renew_notify INTEGER NOT NULL DEFAULT 1;",
            "ALTER TABLE bot_users ADD COLUMN quota_notify INTEGER NOT NULL DEFAULT 1;",
            "ALTER TABLE bot_users ADD COLUMN renew_notified_at INTEGER;",
        ] {
            let _ = d1.query(alter, vec![]).await;
        }
        d1.query(
            "CREATE TABLE IF NOT EXISTS bot_config (
               key TEXT PRIMARY KEY,
               value TEXT NOT NULL
             );",
            vec![],
        )
        .await?;
        Ok(())
    }

    pub async fn upsert_user(
        &self,
        user_id: i64,
        username: &str,
        first_name: &str,
        default_emoji: EmojiMode,
    ) -> Result<BotUserRecord> {
        let now = unix_now();
        match &self.inner {
            StoreBackend::D1(d1) => {
                d1.query(
                    "INSERT INTO bot_users (user_id, username, first_name, emoji_mode, created_at, updated_at)
                     VALUES (?, ?, ?, ?, ?, ?)
                     ON CONFLICT(user_id) DO UPDATE SET
                       username = excluded.username,
                       first_name = excluded.first_name,
                       updated_at = excluded.updated_at;",
                    vec![
                        json!(user_id),
                        json!(username),
                        json!(first_name),
                        json!(default_emoji.as_str()),
                        json!(now),
                        json!(now),
                    ],
                )
                .await?;
                let rows = d1
                    .query(
                        "SELECT user_id, username, first_name, key_id, key_prefix, key_hash, plan,
                                channel_joined, has_key, expires_at, emoji_mode,
                                ip_whitelist, renew_notify, quota_notify, renew_notified_at,
                                created_at, updated_at
                         FROM bot_users WHERE user_id = ? LIMIT 1;",
                        vec![json!(user_id)],
                    )
                    .await?;
                rows.first()
                    .and_then(parse_user_row)
                    .ok_or_else(|| anyhow!("failed to reload user {user_id}"))
            }
            StoreBackend::Memory(mem) => {
                let mut entry = mem.users.entry(user_id).or_insert_with(|| BotUserRecord {
                    user_id,
                    username: username.to_string(),
                    first_name: first_name.to_string(),
                    key_id: None,
                    key_prefix: String::new(),
                    key_hash: String::new(),
                    plan: "free".to_string(),
                    channel_joined: false,
                    has_key: false,
                    expires_at: None,
                    emoji_mode: default_emoji,
                    ip_whitelist: String::new(),
                    renew_notify: true,
                    quota_notify: true,
                    renew_notified_at: None,
                    created_at: now,
                    updated_at: now,
                });
                entry.username = username.to_string();
                entry.first_name = first_name.to_string();
                entry.updated_at = now;
                Ok(entry.clone())
            }
        }
    }

    pub async fn get_user(&self, user_id: i64) -> Option<BotUserRecord> {
        match &self.inner {
            StoreBackend::D1(d1) => d1
                .query(
                    "SELECT user_id, username, first_name, key_id, key_prefix, key_hash, plan,
                            channel_joined, has_key, expires_at, emoji_mode,
                            ip_whitelist, renew_notify, quota_notify, renew_notified_at,
                            created_at, updated_at
                     FROM bot_users WHERE user_id = ? LIMIT 1;",
                    vec![json!(user_id)],
                )
                .await
                .ok()
                .and_then(|rows| rows.first().and_then(parse_user_row)),
            StoreBackend::Memory(mem) => mem.users.get(&user_id).map(|u| u.clone()),
        }
    }

    pub async fn set_channel_joined(&self, user_id: i64, joined: bool) -> Result<()> {
        let now = unix_now();
        match &self.inner {
            StoreBackend::D1(d1) => {
                d1.query(
                    "UPDATE bot_users SET channel_joined = ?, updated_at = ? WHERE user_id = ?;",
                    vec![json!(if joined { 1 } else { 0 }), json!(now), json!(user_id)],
                )
                .await?;
            }
            StoreBackend::Memory(mem) => {
                if let Some(mut u) = mem.users.get_mut(&user_id) {
                    u.channel_joined = joined;
                    u.updated_at = now;
                }
            }
        }
        Ok(())
    }

    pub async fn set_ip_whitelist(&self, user_id: i64, ips: &str) -> Result<()> {
        let now = unix_now();
        let cleaned = ips.trim();
        match &self.inner {
            StoreBackend::D1(d1) => {
                d1.query(
                    "UPDATE bot_users SET ip_whitelist = ?, updated_at = ? WHERE user_id = ?;",
                    vec![json!(cleaned), json!(now), json!(user_id)],
                )
                .await?;
            }
            StoreBackend::Memory(mem) => {
                if let Some(mut u) = mem.users.get_mut(&user_id) {
                    u.ip_whitelist = cleaned.to_string();
                    u.updated_at = now;
                }
            }
        }
        Ok(())
    }

    pub async fn set_renew_notify(&self, user_id: i64, enabled: bool) -> Result<()> {
        let now = unix_now();
        match &self.inner {
            StoreBackend::D1(d1) => {
                d1.query(
                    "UPDATE bot_users SET renew_notify = ?, updated_at = ? WHERE user_id = ?;",
                    vec![json!(if enabled { 1 } else { 0 }), json!(now), json!(user_id)],
                )
                .await?;
            }
            StoreBackend::Memory(mem) => {
                if let Some(mut u) = mem.users.get_mut(&user_id) {
                    u.renew_notify = enabled;
                    u.updated_at = now;
                }
            }
        }
        Ok(())
    }

    pub async fn set_quota_notify(&self, user_id: i64, enabled: bool) -> Result<()> {
        let now = unix_now();
        match &self.inner {
            StoreBackend::D1(d1) => {
                d1.query(
                    "UPDATE bot_users SET quota_notify = ?, updated_at = ? WHERE user_id = ?;",
                    vec![json!(if enabled { 1 } else { 0 }), json!(now), json!(user_id)],
                )
                .await?;
            }
            StoreBackend::Memory(mem) => {
                if let Some(mut u) = mem.users.get_mut(&user_id) {
                    u.quota_notify = enabled;
                    u.updated_at = now;
                }
            }
        }
        Ok(())
    }

    /// Renew a user's free plan for another 30 days and clear the pending reminder flag.
    pub async fn renew_free_plan(&self, user_id: i64) -> Result<i64> {
        let now = unix_now();
        let new_exp = now + 30 * 86_400;
        let existing = self.get_user(user_id).await;
        match &self.inner {
            StoreBackend::D1(d1) => {
                d1.query(
                    "UPDATE bot_users SET expires_at = ?, renew_notified_at = NULL, updated_at = ?
                     WHERE user_id = ?;",
                    vec![json!(new_exp), json!(now), json!(user_id)],
                )
                .await?;
                if let Some(u) = existing {
                    if !u.key_hash.is_empty() {
                        let _ = d1
                            .query(
                                "UPDATE api_keys SET status = 'active' WHERE key_hash = ?;",
                                vec![json!(u.key_hash)],
                            )
                            .await;
                    }
                }
            }
            StoreBackend::Memory(mem) => {
                let mut kh = String::new();
                if let Some(mut u) = mem.users.get_mut(&user_id) {
                    u.expires_at = Some(new_exp);
                    u.renew_notified_at = None;
                    u.updated_at = now;
                    kh = u.key_hash.clone();
                }
                if !kh.is_empty() {
                    if let Some(mut k) = mem.keys.get_mut(&kh) {
                        k.status = "active".to_string();
                    }
                }
            }
        }
        Ok(new_exp)
    }

    /// Return users with `renew_notify = 1` whose free cycle expired and haven't been notified yet.
    pub async fn due_renewal_reminders(&self) -> Vec<i64> {
        let now = unix_now();
        match &self.inner {
            StoreBackend::D1(d1) => d1
                .query(
                    "SELECT user_id FROM bot_users
                     WHERE renew_notify = 1
                       AND has_key = 1
                       AND plan = 'free'
                       AND expires_at IS NOT NULL
                       AND expires_at <= ?
                       AND (renew_notified_at IS NULL OR renew_notified_at < expires_at)
                     LIMIT 50;",
                    vec![json!(now)],
                )
                .await
                .unwrap_or_default()
                .into_iter()
                .filter_map(|r| r.get("user_id").and_then(Value::as_i64))
                .collect(),
            StoreBackend::Memory(mem) => mem
                .users
                .iter()
                .filter(|u| {
                    u.renew_notify
                        && u.has_key
                        && u.plan == "free"
                        && u.expires_at.is_some_and(|e| e <= now)
                        && u.renew_notified_at
                            .is_none_or(|n| u.expires_at.is_some_and(|e| n < e))
                })
                .map(|u| u.user_id)
                .collect(),
        }
    }

    pub async fn mark_renew_notified(&self, user_id: i64) {
        let now = unix_now();
        match &self.inner {
            StoreBackend::D1(d1) => {
                let _ = d1
                    .query(
                        "UPDATE bot_users SET renew_notified_at = ? WHERE user_id = ?;",
                        vec![json!(now), json!(user_id)],
                    )
                    .await;
            }
            StoreBackend::Memory(mem) => {
                if let Some(mut u) = mem.users.get_mut(&user_id) {
                    u.renew_notified_at = Some(now);
                }
            }
        }
    }

    pub async fn get_maintenance(&self) -> bool {
        match &self.inner {
            StoreBackend::D1(d1) => d1
                .query(
                    "SELECT value FROM bot_config WHERE key = 'maintenance' LIMIT 1;",
                    vec![],
                )
                .await
                .ok()
                .and_then(|rows| {
                    rows.first()
                        .and_then(|r| r.get("value").and_then(Value::as_str))
                        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
                })
                .unwrap_or(false),
            StoreBackend::Memory(mem) => mem
                .config
                .get("maintenance")
                .is_some_and(|v| v.as_str() == "1"),
        }
    }

    pub async fn set_maintenance(&self, enabled: bool) -> Result<()> {
        let val = if enabled { "1" } else { "0" };
        match &self.inner {
            StoreBackend::D1(d1) => {
                d1.query(
                    "INSERT INTO bot_config (key, value) VALUES ('maintenance', ?)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value;",
                    vec![json!(val)],
                )
                .await?;
            }
            StoreBackend::Memory(mem) => {
                mem.config.insert("maintenance".to_string(), val.to_string());
            }
        }
        Ok(())
    }

    pub async fn get_all_bot_user_ids(&self) -> Vec<i64> {
        match &self.inner {
            StoreBackend::D1(d1) => d1
                .query("SELECT user_id FROM bot_users ORDER BY user_id ASC;", vec![])
                .await
                .unwrap_or_default()
                .into_iter()
                .filter_map(|r| r.get("user_id").and_then(Value::as_i64))
                .collect(),
            StoreBackend::Memory(mem) => mem.users.iter().map(|u| u.user_id).collect(),
        }
    }

    pub async fn total_requests_aggregate(&self) -> u64 {
        match &self.inner {
            StoreBackend::D1(d1) => d1
                .query(
                    "SELECT COALESCE(SUM(request_count), 0) AS reqs FROM api_keys;",
                    vec![],
                )
                .await
                .ok()
                .and_then(|rows| rows.first().map(|r| as_u64(r, "reqs")))
                .unwrap_or(0),
            StoreBackend::Memory(mem) => mem.keys.iter().map(|k| k.request_count).sum(),
        }
    }

    #[allow(dead_code)]
    pub async fn set_emoji_mode(&self, user_id: i64, mode: EmojiMode) -> Result<()> {
        let now = unix_now();
        match &self.inner {
            StoreBackend::D1(d1) => {
                d1.query(
                    "UPDATE bot_users SET emoji_mode = ?, updated_at = ? WHERE user_id = ?;",
                    vec![json!(mode.as_str()), json!(now), json!(user_id)],
                )
                .await?;
            }
            StoreBackend::Memory(mem) => {
                if let Some(mut u) = mem.users.get_mut(&user_id) {
                    u.emoji_mode = mode;
                    u.updated_at = now;
                }
            }
        }
        Ok(())
    }

    pub async fn get_key_by_hash(&self, key_hash: &str) -> Option<ApiKeyRecord> {
        if key_hash.is_empty() {
            return None;
        }
        match &self.inner {
            StoreBackend::D1(d1) => d1
                .query(
                    "SELECT id, key_hash, key_prefix, label, tier, rpm_limit, daily_limit,
                            request_count, status, created_at, last_used_at
                     FROM api_keys WHERE key_hash = ? LIMIT 1;",
                    vec![json!(key_hash)],
                )
                .await
                .ok()
                .and_then(|rows| rows.first().and_then(parse_key_row)),
            StoreBackend::Memory(mem) => mem.keys.get(key_hash).map(|k| k.clone()),
        }
    }

    /// Issue a fresh key (or rotate an existing one, revoking the previous hash cleanly).
    pub async fn issue_or_rotate_key(
        &self,
        user_id: i64,
        label: &str,
        plan_id: &str,
    ) -> Result<(GeneratedKey, ApiKeyRecord)> {
        let plan = find_plan(plan_id).unwrap_or_else(|| find_plan("free").unwrap());
        let gen = generate_api_key();
        let now = unix_now();
        let safe_label = if label.trim().is_empty() {
            format!("tg:{user_id}")
        } else {
            label.trim().to_string()
        };

        // Revoke old key if user already owns one.
        if let Some(existing) = self.get_user(user_id).await {
            if !existing.key_hash.is_empty() {
                let _ = self.revoke_key_by_hash(&existing.key_hash).await;
            }
        }

        let key_record = match &self.inner {
            StoreBackend::D1(d1) => {
                d1.query(
                    "INSERT INTO api_keys (key_hash, key_prefix, label, tier, rpm_limit, daily_limit, request_count, status, created_at)
                     VALUES (?, ?, ?, ?, ?, ?, 0, 'active', ?);",
                    vec![
                        json!(gen.key_hash),
                        json!(gen.key_prefix),
                        json!(safe_label),
                        json!(plan.id),
                        json!(plan.rpm),
                        json!(plan.rpd),
                        json!(now),
                    ],
                )
                .await?;
                let rec = self
                    .get_key_by_hash(&gen.key_hash)
                    .await
                    .ok_or_else(|| anyhow!("failed to fetch newly created API key"))?;
                let exp = now + 30 * 86_400;
                d1.query(
                    "UPDATE bot_users SET key_id = ?, key_prefix = ?, key_hash = ?, plan = ?, has_key = 1,
                       expires_at = COALESCE(expires_at, ?), updated_at = ?
                     WHERE user_id = ?;",
                    vec![
                        json!(rec.id),
                        json!(gen.key_prefix),
                        json!(gen.key_hash),
                        json!(plan.id),
                        json!(exp),
                        json!(now),
                        json!(user_id),
                    ],
                )
                .await?;
                rec
            }
            StoreBackend::Memory(mem) => {
                let id = mem
                    .next_id
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let rec = ApiKeyRecord {
                    id,
                    key_hash: gen.key_hash.clone(),
                    key_prefix: gen.key_prefix.clone(),
                    label: safe_label,
                    tier: plan.id.to_string(),
                    rpm_limit: plan.rpm,
                    daily_limit: plan.rpd,
                    request_count: 0,
                    status: "active".to_string(),
                    created_at: now,
                    last_used_at: None,
                };
                mem.keys.insert(gen.key_hash.clone(), rec.clone());
                if let Some(mut u) = mem.users.get_mut(&user_id) {
                    u.key_id = Some(id);
                    u.key_prefix = gen.key_prefix.clone();
                    u.key_hash = gen.key_hash.clone();
                    u.plan = plan.id.to_string();
                    u.has_key = true;
                    u.updated_at = now;
                }
                rec
            }
        };

        Ok((gen, key_record))
    }

    /// Generate a standalone labeled key for Owner `/genkey`.
    pub async fn create_standalone_key(
        &self,
        label: &str,
        plan_id: &str,
        custom_rpm: Option<u64>,
        custom_rpd: Option<u64>,
    ) -> Result<(GeneratedKey, ApiKeyRecord)> {
        let plan = find_plan(plan_id).unwrap_or_else(|| find_plan("pro").unwrap());
        let rpm = custom_rpm.unwrap_or(plan.rpm);
        let rpd = custom_rpd.unwrap_or(plan.rpd);
        let gen = generate_api_key();
        let now = unix_now();

        let rec = match &self.inner {
            StoreBackend::D1(d1) => {
                d1.query(
                    "INSERT INTO api_keys (key_hash, key_prefix, label, tier, rpm_limit, daily_limit, request_count, status, created_at)
                     VALUES (?, ?, ?, ?, ?, ?, 0, 'active', ?);",
                    vec![
                        json!(gen.key_hash),
                        json!(gen.key_prefix),
                        json!(label.trim()),
                        json!(plan.id),
                        json!(rpm),
                        json!(rpd),
                        json!(now),
                    ],
                )
                .await?;
                self.get_key_by_hash(&gen.key_hash)
                    .await
                    .ok_or_else(|| anyhow!("failed to read generated key"))?
            }
            StoreBackend::Memory(mem) => {
                let id = mem
                    .next_id
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let r = ApiKeyRecord {
                    id,
                    key_hash: gen.key_hash.clone(),
                    key_prefix: gen.key_prefix.clone(),
                    label: label.trim().to_string(),
                    tier: plan.id.to_string(),
                    rpm_limit: rpm,
                    daily_limit: rpd,
                    request_count: 0,
                    status: "active".to_string(),
                    created_at: now,
                    last_used_at: None,
                };
                mem.keys.insert(gen.key_hash.clone(), r.clone());
                r
            }
        };
        Ok((gen, rec))
    }

    pub async fn revoke_key_by_hash(&self, key_hash: &str) -> Result<bool> {
        match &self.inner {
            StoreBackend::D1(d1) => {
                d1.query(
                    "UPDATE api_keys SET status = 'revoked' WHERE key_hash = ?;",
                    vec![json!(key_hash)],
                )
                .await?;
                Ok(true)
            }
            StoreBackend::Memory(mem) => {
                if let Some(mut k) = mem.keys.get_mut(key_hash) {
                    k.status = "revoked".to_string();
                    return Ok(true);
                }
                Ok(false)
            }
        }
    }

    pub async fn revoke_key_by_prefix(&self, prefix: &str) -> Result<usize> {
        let p = prefix.trim();
        if p.len() < 8 {
            return Err(anyhow!("Prefix too short (provide at least 8 characters)"));
        }
        match &self.inner {
            StoreBackend::D1(d1) => {
                let rows = d1
                    .query(
                        "SELECT key_hash FROM api_keys WHERE key_prefix LIKE ? AND status = 'active';",
                        vec![json!(format!("{p}%"))],
                    )
                    .await?;
                let mut count = 0usize;
                for r in rows {
                    if let Some(h) = r.get("key_hash").and_then(Value::as_str) {
                        let _ = self.revoke_key_by_hash(h).await;
                        count += 1;
                    }
                }
                Ok(count)
            }
            StoreBackend::Memory(mem) => {
                let mut count = 0usize;
                for mut k in mem.keys.iter_mut() {
                    if k.key_prefix.starts_with(p) && k.status == "active" {
                        k.status = "revoked".to_string();
                        count += 1;
                    }
                }
                Ok(count)
            }
        }
    }

    /// Upgrade/downgrade a Telegram user's plan & live D1 key limits.
    pub async fn set_user_plan(&self, user_id: i64, plan_id: &str, days: i64) -> Result<()> {
        let plan = find_plan(plan_id).ok_or_else(|| anyhow!("Unknown plan: {plan_id}"))?;
        let now = unix_now();
        let expires = if plan.id == "free" || days <= 0 {
            None
        } else {
            Some(now + days * 86_400)
        };

        let existing = self.get_user(user_id).await;
        match &self.inner {
            StoreBackend::D1(d1) => {
                d1.query(
                    "UPDATE bot_users SET plan = ?, expires_at = ?, updated_at = ? WHERE user_id = ?;",
                    vec![
                        json!(plan.id),
                        expires.map(Value::from).unwrap_or(Value::Null),
                        json!(now),
                        json!(user_id),
                    ],
                )
                .await?;
                if let Some(u) = existing {
                    if !u.key_hash.is_empty() {
                        d1.query(
                            "UPDATE api_keys SET tier = ?, rpm_limit = ?, daily_limit = ?, status = 'active'
                             WHERE key_hash = ?;",
                            vec![
                                json!(plan.id),
                                json!(plan.rpm),
                                json!(plan.rpd),
                                json!(u.key_hash),
                            ],
                        )
                        .await?;
                    }
                }
            }
            StoreBackend::Memory(mem) => {
                let mut key_hash = String::new();
                if let Some(mut u) = mem.users.get_mut(&user_id) {
                    u.plan = plan.id.to_string();
                    u.expires_at = expires;
                    u.updated_at = now;
                    key_hash = u.key_hash.clone();
                }
                if !key_hash.is_empty() {
                    if let Some(mut k) = mem.keys.get_mut(&key_hash) {
                        k.tier = plan.id.to_string();
                        k.rpm_limit = plan.rpm;
                        k.daily_limit = plan.rpd;
                        k.status = "active".to_string();
                    }
                }
            }
        }
        Ok(())
    }

    pub async fn admin_stats(&self) -> AdminStats {
        let maint = self.get_maintenance().await;
        match &self.inner {
            StoreBackend::D1(d1) => {
                let mut st = AdminStats {
                    d1_connected: true,
                    maintenance: maint,
                    ..Default::default()
                };
                if let Ok(rows) = d1
                    .query(
                        "SELECT
                           COUNT(*) AS total,
                           SUM(CASE WHEN status = 'active' THEN 1 ELSE 0 END) AS active,
                           SUM(CASE WHEN status != 'active' THEN 1 ELSE 0 END) AS revoked,
                           COALESCE(SUM(request_count), 0) AS reqs
                         FROM api_keys;",
                        vec![],
                    )
                    .await
                {
                    if let Some(r) = rows.first() {
                        st.total_keys = as_u64(r, "total");
                        st.active_keys = as_u64(r, "active");
                        st.revoked_keys = as_u64(r, "revoked");
                        st.total_requests = as_u64(r, "reqs");
                    }
                }
                if let Ok(rows) = d1
                    .query("SELECT COUNT(*) AS cnt FROM bot_users;", vec![])
                    .await
                {
                    if let Some(r) = rows.first() {
                        st.total_bot_users = as_u64(r, "cnt");
                    }
                }
                if let Ok(rows) = d1
                    .query(
                        "SELECT id, key_hash, key_prefix, label, tier, rpm_limit, daily_limit,
                                request_count, status, created_at, last_used_at
                         FROM api_keys ORDER BY id DESC LIMIT 8;",
                        vec![],
                    )
                    .await
                {
                    st.recent_keys = rows.iter().filter_map(parse_key_row).collect();
                }
                st
            }
            StoreBackend::Memory(mem) => {
                let mut active = 0;
                let mut revoked = 0;
                let mut reqs = 0;
                let mut recent: Vec<ApiKeyRecord> = Vec::new();
                for k in mem.keys.iter() {
                    if k.status == "active" {
                        active += 1;
                    } else {
                        revoked += 1;
                    }
                    reqs += k.request_count;
                    recent.push(k.clone());
                }
                recent.sort_by(|a, b| b.id.cmp(&a.id));
                recent.truncate(8);
                AdminStats {
                    total_keys: mem.keys.len() as u64,
                    active_keys: active,
                    revoked_keys: revoked,
                    total_requests: reqs,
                    total_bot_users: mem.users.len() as u64,
                    d1_connected: false,
                    maintenance: maint,
                    recent_keys: recent,
                }
            }
        }
    }
}

fn as_u64(v: &Value, k: &str) -> u64 {
    v.get(k)
        .and_then(|x| x.as_u64().or_else(|| x.as_i64().map(|i| i.max(0) as u64)))
        .unwrap_or(0)
}

fn as_i64(v: &Value, k: &str) -> i64 {
    v.get(k).and_then(Value::as_i64).unwrap_or(0)
}

fn as_str(v: &Value, k: &str) -> String {
    v.get(k)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn parse_user_row(v: &Value) -> Option<BotUserRecord> {
    Some(BotUserRecord {
        user_id: v.get("user_id")?.as_i64()?,
        username: as_str(v, "username"),
        first_name: as_str(v, "first_name"),
        key_id: v.get("key_id").and_then(Value::as_i64),
        key_prefix: as_str(v, "key_prefix"),
        key_hash: as_str(v, "key_hash"),
        plan: {
            let p = as_str(v, "plan");
            if p.is_empty() {
                "free".to_string()
            } else {
                p
            }
        },
        channel_joined: as_i64(v, "channel_joined") != 0,
        has_key: as_i64(v, "has_key") != 0,
        expires_at: v.get("expires_at").and_then(Value::as_i64),
        emoji_mode: EmojiMode::parse(&as_str(v, "emoji_mode")),
        ip_whitelist: as_str(v, "ip_whitelist"),
        renew_notify: v.get("renew_notify").and_then(Value::as_i64).unwrap_or(1) != 0,
        quota_notify: v.get("quota_notify").and_then(Value::as_i64).unwrap_or(1) != 0,
        renew_notified_at: v.get("renew_notified_at").and_then(Value::as_i64),
        created_at: as_i64(v, "created_at"),
        updated_at: as_i64(v, "updated_at"),
    })
}

fn parse_key_row(v: &Value) -> Option<ApiKeyRecord> {
    Some(ApiKeyRecord {
        id: v.get("id")?.as_i64()?,
        key_hash: as_str(v, "key_hash"),
        key_prefix: as_str(v, "key_prefix"),
        label: as_str(v, "label"),
        tier: as_str(v, "tier"),
        rpm_limit: as_u64(v, "rpm_limit"),
        daily_limit: as_u64(v, "daily_limit"),
        request_count: as_u64(v, "request_count"),
        status: as_str(v, "status"),
        created_at: as_i64(v, "created_at"),
        last_used_at: v.get("last_used_at").and_then(Value::as_i64),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_generation_matches_velox_format() {
        let g = generate_api_key();
        assert!(g.raw_key.starts_with("vx_live_"));
        assert_eq!(g.raw_key.len(), 8 + 48);
        assert_eq!(g.key_hash.len(), 64);
        assert_eq!(g.key_hash, sha256_hex(&g.raw_key));
        assert!(g.key_prefix.contains("..."));
    }

    #[tokio::test]
    async fn memory_store_full_lifecycle() {
        let store = Store {
            inner: StoreBackend::Memory(MemStore {
                next_id: Arc::new(std::sync::atomic::AtomicI64::new(1)),
                ..Default::default()
            }),
        };
        let u = store
            .upsert_user(42, "dev", "Dev", EmojiMode::Premium)
            .await
            .unwrap();
        assert!(!u.has_key);

        let (g1, k1) = store.issue_or_rotate_key(42, "tg:42", "free").await.unwrap();
        assert_eq!(k1.status, "active");
        assert_eq!(k1.daily_limit, 750);

        store.set_user_plan(42, "ultra", 30).await.unwrap();
        let upgraded = store.get_key_by_hash(&g1.key_hash).await.unwrap();
        assert_eq!(upgraded.tier, "ultra");
        assert_eq!(upgraded.rpm_limit, 600);

        let (g2, _) = store.issue_or_rotate_key(42, "tg:42", "ultra").await.unwrap();
        assert_eq!(
            store.get_key_by_hash(&g1.key_hash).await.unwrap().status,
            "revoked"
        );
        assert_eq!(
            store.get_key_by_hash(&g2.key_hash).await.unwrap().status,
            "active"
        );
    }
}
