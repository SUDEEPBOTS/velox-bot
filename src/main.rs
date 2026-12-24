//! Velox API Bot entrypoint — Bot API 10.1 Rich Messages + direct Cloudflare D1 (`KEYS_DB`).

mod ai;
mod bot_api;
mod config;
mod d1;
mod handlers;
mod health;
mod ui;

use crate::ai::AiEngine;
use crate::bot_api::{BotApi, BotCommandSpec};
use crate::config::AppConfig;
use crate::d1::Store;
use crate::handlers::{handle_callback, handle_guest_message, handle_message, AppState};
use crate::health::{serve_health, HealthProbe};
use crate::ui::emoji::EmojiCtx;
use crate::ui::rich::build_renewal_reminder_card;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tracing::{info, warn};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let _ = dotenvy::dotenv();
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let cfg = AppConfig::from_env()?;
    let started_at = Instant::now();
    let store = Store::init(&cfg).await;
    let d1_ok = store.is_d1();
    let bot = BotApi::new(&cfg.bot_token);
    let health = HealthProbe::new(&cfg.api_base_url);

    // Verify bot identity and register slash command menu.
    let me = bot.get_me().await?;
    info!(
        "Velox API Bot online as @{} (id={}, d1={})",
        me.username.clone().unwrap_or_default(),
        me.id,
        d1_ok
    );
    let _ = bot
        .set_my_commands(&[
            BotCommandSpec { command: "start", description: "Home & quick onboarding" },
            BotCommandSpec { command: "key", description: "View, rotate or revoke API key" },
            BotCommandSpec { command: "plan", description: "Current plan & live quota" },
            BotCommandSpec { command: "renew", description: "Renew monthly free plan" },
            BotCommandSpec { command: "plans", description: "Compare tiers & pricing" },
            BotCommandSpec { command: "docs", description: "cURL, Rust & Python quickstart" },
            BotCommandSpec { command: "status", description: "Service ping, RAM & requests" },
            BotCommandSpec { command: "settings", description: "IP whitelist & alerts" },
            BotCommandSpec { command: "setip", description: "Configure IP whitelist" },
            BotCommandSpec { command: "help", description: "All bot commands" },
        ])
        .await;

    // Lightweight Axum health server for Railway / Docker / uptime probes.
    let port = cfg.port;
    tokio::spawn(async move {
        if let Err(e) = serve_health(port, started_at, d1_ok).await {
            warn!("Health server stopped: {e}");
        }
    });

    let ai = AiEngine::new(&cfg);
    let maint = store.get_maintenance().await;
    info!("AI engine enabled={} maintenance={}", ai.enabled(), maint);
    let state = Arc::new(AppState {
        cfg,
        store,
        health,
        bot: bot.clone(),
        ai,
        maintenance: Arc::new(std::sync::atomic::AtomicBool::new(maint)),
    });

    // Hourly background job sending monthly Free-plan renewal reminders (for users with renew_notify=ON).
    let rem_state = Arc::clone(&state);
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(3600));
        loop {
            interval.tick().await;
            let due = rem_state.store.due_renewal_reminders().await;
            for uid in due {
                let ctx = EmojiCtx::new(rem_state.cfg.default_emoji_mode.should_use_premium(true));
                let card = build_renewal_reminder_card(ctx);
                rem_state.bot.send_card(uid, None, &card).await;
                rem_state.store.mark_renew_notified(uid).await;
            }
        }
    });

    let mut offset: i64 = 0;
    let shutdown = async {
        #[cfg(unix)]
        {
            if let Ok(mut sigterm) =
                tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = sigterm.recv() => {}
                }
            } else {
                let _ = tokio::signal::ctrl_c().await;
            }
        }
        #[cfg(not(unix))]
        {
            let _ = tokio::signal::ctrl_c().await;
        }
    };
    tokio::pin!(shutdown);

    loop {
        tokio::select! {
            _ = &mut shutdown => {
                info!("Shutdown signal received — exiting cleanly");
                break;
            }
            res = bot.get_updates(offset, 25) => {
                match res {
                    Ok(updates) => {
                        for upd in updates {
                            offset = offset.max(upd.update_id + 1);
                            if let Some(msg) = upd.message {
                                let st = Arc::clone(&state);
                                tokio::spawn(async move {
                                    handle_message(st, msg).await;
                                });
                            } else if let Some(gmsg) = upd.guest_message {
                                let st = Arc::clone(&state);
                                tokio::spawn(async move {
                                    handle_guest_message(st, gmsg).await;
                                });
                            } else if let Some(cq) = upd.callback_query {
                                let st = Arc::clone(&state);
                                tokio::spawn(async move {
                                    handle_callback(st, cq).await;
                                });
                            }
                        }
                    }
                    Err(e) => {
                        warn!("getUpdates error: {e}");
                        tokio::time::sleep(Duration::from_secs(2)).await;
                    }
                }
            }
        }
    }

    Ok(())
}
