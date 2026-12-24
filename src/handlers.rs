//! Command & callback router for Velox API Bot.

use crate::ai::AiEngine;
use crate::bot_api::{BotApi, BtnStyle, RichButton, RichCard, TgCallbackQuery, TgMessage};
use crate::config::{find_plan, AppConfig};
use crate::d1::{BotUserRecord, Store};
use crate::health::{process_ram_mb, HealthProbe};
use crate::ui::emoji::{escape_html, EmojiCtx};
use crate::ui::rich::{
    build_admin_card, build_ai_reply_card, build_broadcast_summary_card, build_docs_card,
    build_guest_card, build_help_card, build_key_card, build_maintenance_card, build_plan_card,
    build_plans_card, build_revoke_confirm_card, build_settings_card, build_start_card,
    build_status_card, build_thinking_card,
};
use once_cell::sync::Lazy;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tracing::info;

static MAINT_COOLDOWN: Lazy<Mutex<HashMap<(i64, i64), Instant>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));

fn should_send_maintenance(chat_id: i64, user_id: i64, is_group: bool) -> bool {
    let window = if is_group {
        Duration::from_secs(60)
    } else {
        Duration::from_secs(15)
    };
    let now = Instant::now();
    let mut map = MAINT_COOLDOWN.lock().unwrap_or_else(|e| e.into_inner());
    if map.len() > 500 {
        map.retain(|_, ts| now.duration_since(*ts) < Duration::from_secs(120));
    }
    if let Some(last) = map.get(&(chat_id, user_id)) {
        if now.duration_since(*last) < window {
            return false;
        }
    }
    map.insert((chat_id, user_id), now);
    true
}

#[derive(Clone)]
pub struct AppState {
    pub cfg: AppConfig,
    pub store: Store,
    pub health: HealthProbe,
    pub bot: BotApi,
    pub ai: AiEngine,
    pub maintenance: Arc<AtomicBool>,
}

fn is_owner(cfg: &AppConfig, user_id: i64) -> bool {
    cfg.owner_id != 0 && user_id == cfg.owner_id
}

async fn load_user_and_ctx(
    state: &AppState,
    user_id: i64,
    username: &str,
    first_name: &str,
    tg_premium: bool,
) -> (BotUserRecord, EmojiCtx) {
    let mut user = state
        .store
        .upsert_user(user_id, username, first_name, state.cfg.default_emoji_mode)
        .await
        .unwrap_or(BotUserRecord {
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
            emoji_mode: state.cfg.default_emoji_mode,
            ip_whitelist: String::new(),
            renew_notify: true,
            quota_notify: true,
            renew_notified_at: None,
            created_at: 0,
            updated_at: 0,
        });

    if !state.cfg.force_sub_channel.is_empty() && !user.channel_joined {
        if state
            .bot
            .is_channel_member(&state.cfg.force_sub_channel, user_id)
            .await
        {
            let _ = state.store.set_channel_joined(user_id, true).await;
            user.channel_joined = true;
        }
    } else if state.cfg.force_sub_channel.is_empty() {
        user.channel_joined = true;
    }

    let ctx = EmojiCtx::new(user.emoji_mode.should_use_premium(tg_premium));
    (user, ctx)
}

/// Strip `@BotUsername` from a mention message and return the trailing query if mentioned.
fn extract_bot_mention_query(text: &str, bot_username: &str) -> Option<String> {
    let needle = format!("@{}", bot_username.trim_start_matches('@').to_ascii_lowercase());
    let low = text.to_ascii_lowercase();
    let idx = low.find(&needle)?;
    let before = &text[..idx];
    let after = &text[idx + needle.len()..];
    let combined = format!("{before} {after}").trim().to_string();
    Some(combined)
}

fn is_shortcut_or_greeting(q: &str) -> bool {
    let low = q.trim().to_ascii_lowercase();
    low.is_empty()
        || matches!(
            low.as_str(),
            "hi" | "hello" | "hey" | "hii" | "helo" | "start" | "home" | "key" | "api key"
                | "doc" | "docs" | "api doc" | "api docs"
                | "plan" | "plans" | "price" | "pricing"
                | "status" | "ping"
        )
        || low.contains("documentation")
        || low.contains("pricing")
}

/// Handle Telegram Bot API 10.1+ Ghost Mode (`guest_message`) from any chat without being a member.
/// Sends an immediate `✨ Thinking…` placeholder with live timer and edits it in-place with
/// the final Rich Message (copyable code blocks + premium emojis) once the AI finishes!
pub async fn handle_guest_message(state: Arc<AppState>, msg: TgMessage) {
    let Some(qid) = msg.guest_query_id.clone() else {
        return;
    };
    let text = msg.text.unwrap_or_default();
    let query = extract_bot_mention_query(&text, &state.cfg.bot_username)
        .unwrap_or_else(|| text.trim().to_string());
    let tg_prem = msg.from.as_ref().is_some_and(|u| u.is_premium);
    let uid = msg.from.as_ref().map(|u| u.id).unwrap_or(0);
    let ctx = EmojiCtx::new(state.cfg.default_emoji_mode.should_use_premium(tg_prem));
    if state.maintenance.load(Ordering::Relaxed) && !is_owner(&state.cfg, uid) {
        let card = build_maintenance_card(ctx);
        state.bot.answer_guest_query(&qid, &state.cfg.bot_name, &card).await;
        return;
    }
    info!("GUEST user={:?} q={:?}", msg.from.as_ref().map(|u| u.id), query);

    if !is_shortcut_or_greeting(&query) && state.ai.enabled() {
        let replied_mid = msg.reply_to_message.as_ref().map(|r| r.message_id);
        let replied_text = msg
            .reply_to_message
            .as_ref()
            .and_then(|r| r.text.clone());
        let conv_key = (msg.chat.id, uid);

        let thinking = build_thinking_card(ctx, 0);
        let maybe_imid = state
            .bot
            .answer_guest_query(&qid, &state.cfg.bot_name, &thinking)
            .await;

        let t0 = std::time::Instant::now();
        let ai_fut = state
            .ai
            .ask_with_context(conv_key, &query, replied_mid, replied_text.as_deref());
        tokio::pin!(ai_fut);

        let result = if let Some(ref imid) = maybe_imid {
            let mut tick = tokio::time::interval(std::time::Duration::from_millis(700));
            tick.tick().await;
            loop {
                tokio::select! {
                    res = &mut ai_fut => break res,
                    _ = tick.tick() => {
                        let tenths = (t0.elapsed().as_millis() / 100) as u64;
                        let upd = build_thinking_card(ctx, tenths.max(1));
                        state.bot.edit_inline_card(imid, &upd).await;
                    }
                }
            }
        } else {
            ai_fut.await
        };

        let final_card = if let Some((answer, provider)) = result {
            info!("GUEST AI replied via {provider} ({}ms)", t0.elapsed().as_millis());
            build_ai_reply_card(ctx, &state.cfg, &query, &answer)
        } else {
            let h = state.health.fetch(false).await;
            build_guest_card(
                ctx,
                &state.cfg,
                &query,
                &h,
                process_ram_mb(),
                state.store.total_requests_aggregate().await,
            )
        };

        if let Some(imid) = maybe_imid {
            state.bot.edit_inline_card(&imid, &final_card).await;
        }
        return;
    }

    let h = state.health.fetch(false).await;
    let ram = process_ram_mb();
    let total_reqs = state.store.total_requests_aggregate().await;
    let card = build_guest_card(ctx, &state.cfg, &query, &h, ram, total_reqs);
    state.bot.answer_guest_query(&qid, &state.cfg.bot_name, &card).await;
}

pub async fn handle_message(state: Arc<AppState>, msg: TgMessage) {
    let Some(from) = msg.from else { return };
    if from.is_bot {
        return;
    }
    let text = msg.text.unwrap_or_default();
    let reply_to_message = msg.reply_to_message;
    let chat_id = msg.chat.id;
    let is_group = msg.chat.r#type == "group" || msg.chat.r#type == "supergroup";
    let uname = from.username.as_deref().unwrap_or("");
    let (user, ctx) = load_user_and_ctx(&state, from.id, uname, &from.first_name, from.is_premium).await;

    if state.maintenance.load(Ordering::Relaxed) && !is_owner(&state.cfg, from.id) {
        if is_group {
            let replied_to_bot = reply_to_message
                .as_ref()
                .and_then(|r| r.from.as_ref())
                .and_then(|u| u.username.as_deref())
                .is_some_and(|u| u.eq_ignore_ascii_case(&state.cfg.bot_username));
            let explicitly_targeted_cmd = parse_command_for_bot(&text, &state.cfg.bot_username)
                .is_some_and(|(_, _, targeted)| targeted);
            let mentioned = extract_bot_mention_query(&text, &state.cfg.bot_username).is_some();
            if explicitly_targeted_cmd || mentioned || replied_to_bot {
                if should_send_maintenance(chat_id, from.id, true) {
                    let card = build_maintenance_card(ctx);
                    state.bot.send_card(chat_id, Some(msg.message_id), &card).await;
                }
            }
        } else if should_send_maintenance(chat_id, from.id, false) {
            let card = build_maintenance_card(ctx);
            state.bot.send_card(chat_id, Some(msg.message_id), &card).await;
        }
        return;
    }

    let Some((cmd, args, _)) = parse_command_for_bot(&text, &state.cfg.bot_username) else {
        // Ignore commands explicitly targeted at another bot (e.g. `/play@OtherBot`).
        if text.trim_start().starts_with('/') {
            return;
        }
        // Respond in groups when mentioned (`@Apiveloxbot ...`) OR when someone
        // replies directly to one of our bot's messages.
        if is_group {
            let replied_to_bot = reply_to_message
                .as_ref()
                .and_then(|r| r.from.as_ref())
                .and_then(|u| u.username.as_deref())
                .is_some_and(|u| u.eq_ignore_ascii_case(&state.cfg.bot_username));
            let mention_q = extract_bot_mention_query(&text, &state.cfg.bot_username)
                .or_else(|| if replied_to_bot { Some(text.trim().to_string()) } else { None });
            if let Some(q) = mention_q {
                if !is_shortcut_or_greeting(&q) && state.ai.enabled() {
                    let replied_mid = reply_to_message.as_ref().map(|r| r.message_id);
                    let replied_text = reply_to_message
                        .as_ref()
                        .and_then(|r| r.text.clone());
                    let conv_key = (chat_id, from.id);

                    let thinking = build_thinking_card(ctx, 0);
                    let maybe_mid = state
                        .bot
                        .send_card_get_id(chat_id, Some(msg.message_id), &thinking)
                        .await;
                    let t0 = std::time::Instant::now();
                    let ai_fut = state.ai.ask_with_context(
                        conv_key,
                        &q,
                        replied_mid,
                        replied_text.as_deref(),
                    );
                    tokio::pin!(ai_fut);

                    let result = if let Some(mid) = maybe_mid {
                        let mut tick = tokio::time::interval(std::time::Duration::from_millis(700));
                        tick.tick().await;
                        loop {
                            tokio::select! {
                                res = &mut ai_fut => break res,
                                _ = tick.tick() => {
                                    let tenths = (t0.elapsed().as_millis() / 100) as u64;
                                    state.bot.edit_card(chat_id, mid, &build_thinking_card(ctx, tenths.max(1))).await;
                                }
                            }
                        }
                    } else {
                        ai_fut.await
                    };

                    if let Some((answer, provider)) = result {
                        info!("GROUP AI replied via {provider} ({}ms)", t0.elapsed().as_millis());
                        let card = build_ai_reply_card(ctx, &state.cfg, &q, &answer);
                        if let Some(mid) = maybe_mid {
                            state.ai.remember_bot_message(chat_id, mid, &answer);
                            state.bot.edit_card(chat_id, mid, &card).await;
                        } else if let Some(sent_mid) = state.bot.send_card_get_id(chat_id, Some(msg.message_id), &card).await {
                            state.ai.remember_bot_message(chat_id, sent_mid, &answer);
                        }
                        return;
                    }
                    let h = state.health.fetch(false).await;
                    let fallback = build_guest_card(
                        ctx,
                        &state.cfg,
                        &q,
                        &h,
                        process_ram_mb(),
                        state.store.total_requests_aggregate().await,
                    );
                    if let Some(mid) = maybe_mid {
                        state.bot.edit_card(chat_id, mid, &fallback).await;
                    } else {
                        state.bot.send_card(chat_id, Some(msg.message_id), &fallback).await;
                    }
                    return;
                }
                let h = state.health.fetch(false).await;
                let ram = process_ram_mb();
                let total_reqs = state.store.total_requests_aggregate().await;
                let card = build_guest_card(ctx, &state.cfg, &q, &h, ram, total_reqs);
                state.bot.send_card(chat_id, Some(msg.message_id), &card).await;
            }
        }
        return;
    };

    info!("CMD user={} cmd=/{}", from.id, cmd);

    match cmd.as_str() {
        "start" => {
            let arg = args.trim().to_ascii_lowercase();
            match arg.as_str() {
                "key" | "apikey" => {
                    let k = state.store.get_key_by_hash(&user.key_hash).await;
                    let card = build_key_card(ctx, &user, k.as_ref(), None);
                    state.bot.send_card(chat_id, Some(msg.message_id), &card).await;
                }
                "plans" | "pricing" => {
                    let card = build_plans_card(ctx, &state.cfg, &user.plan, "pro");
                    state.bot.send_card(chat_id, Some(msg.message_id), &card).await;
                }
                "docs" | "quickstart" => {
                    let card = build_docs_card(ctx, &state.cfg);
                    state.bot.send_card(chat_id, Some(msg.message_id), &card).await;
                }
                "status" => {
                    let h = state.health.fetch(true).await;
                    let total_reqs = state.store.total_requests_aggregate().await;
                    let card = build_status_card(ctx, &h, process_ram_mb(), total_reqs);
                    state.bot.send_card(chat_id, Some(msg.message_id), &card).await;
                }
                _ => {
                    let h = state.health.fetch(false).await;
                    let card = build_start_card(ctx, &state.cfg, &user, &h, is_owner(&state.cfg, from.id));
                    state.bot.send_card(chat_id, Some(msg.message_id), &card).await;
                }
            }
        }
        "key" | "apikey" => {
            let k = state.store.get_key_by_hash(&user.key_hash).await;
            let card = build_key_card(ctx, &user, k.as_ref(), None);
            state.bot.send_card(chat_id, Some(msg.message_id), &card).await;
        }
        "plan" | "usage" | "quota" => {
            let k = state.store.get_key_by_hash(&user.key_hash).await;
            let card = build_plan_card(ctx, &user, k.as_ref());
            state.bot.send_card(chat_id, Some(msg.message_id), &card).await;
        }
        "renew" => {
            if user.plan != "free" {
                let card = simple_card(
                    ctx,
                    "INFO",
                    "Paid Plan Active",
                    "Monthly self-renewal applies only to the Free plan. Contact Support to extend paid plans.",
                );
                state.bot.send_card(chat_id, Some(msg.message_id), &card).await;
                return;
            }
            match state.store.renew_free_plan(from.id).await {
                Ok(_) => {
                    let card = simple_card(
                        ctx,
                        "VERIFIED",
                        "Free Plan Renewed",
                        "Your Free plan has been renewed for another 30 days. Renewal alerts remain active.",
                    );
                    state.bot.send_card(chat_id, Some(msg.message_id), &card).await;
                }
                Err(e) => {
                    let card = simple_card(
                        ctx,
                        "CLOSE",
                        "Renewal Failed",
                        &format!("<code>{}</code>", escape_html(&e.to_string())),
                    );
                    state.bot.send_card(chat_id, Some(msg.message_id), &card).await;
                }
            }
        }
        "setip" => {
            let raw = args.trim();
            if raw.is_empty() {
                let cur = if user.ip_whitelist.is_empty() {
                    "Any IP".to_string()
                } else {
                    escape_html(&user.ip_whitelist)
                };
                let card = simple_card(
                    ctx,
                    "SHIELD",
                    "IP Whitelist",
                    &format!("Current: <code>{cur}</code><br/>Usage: <code>/setip 1.2.3.4, 5.6.7.8</code> or <code>/setip clear</code>"),
                );
                state.bot.send_card(chat_id, Some(msg.message_id), &card).await;
                return;
            }
            let val = if raw.eq_ignore_ascii_case("clear") || raw.eq_ignore_ascii_case("none") || raw.eq_ignore_ascii_case("off") {
                ""
            } else {
                raw
            };
            let _ = state.store.set_ip_whitelist(from.id, val).await;
            let mut updated = user.clone();
            updated.ip_whitelist = val.to_string();
            let card = build_settings_card(ctx, &updated);
            state.bot.send_card(chat_id, Some(msg.message_id), &card).await;
        }
        "plans" | "pricing" | "buy" => {
            let card = build_plans_card(ctx, &state.cfg, &user.plan, "pro");
            state.bot.send_card(chat_id, Some(msg.message_id), &card).await;
        }
        "docs" | "quickstart" => {
            let card = build_docs_card(ctx, &state.cfg);
            state.bot.send_card(chat_id, Some(msg.message_id), &card).await;
        }
        "status" | "ping" => {
            let h = state.health.fetch(true).await;
            let total_reqs = state.store.total_requests_aggregate().await;
            let card = build_status_card(ctx, &h, process_ram_mb(), total_reqs);
            state.bot.send_card(chat_id, Some(msg.message_id), &card).await;
        }
        "settings" => {
            let card = build_settings_card(ctx, &user);
            state.bot.send_card(chat_id, Some(msg.message_id), &card).await;
        }
        "help" => {
            let card = build_help_card(ctx, is_owner(&state.cfg, from.id));
            state.bot.send_card(chat_id, Some(msg.message_id), &card).await;
        }
        "admin" | "stats" => {
            if !is_owner(&state.cfg, from.id) {
                return;
            }
            let st = state.store.admin_stats().await;
            let card = build_admin_card(ctx, &st);
            state.bot.send_card(chat_id, Some(msg.message_id), &card).await;
        }
        "maintenance" | "maint" => {
            if !is_owner(&state.cfg, from.id) {
                return;
            }
            let cur = state.maintenance.load(Ordering::Relaxed);
            let next = match args.trim().to_ascii_lowercase().as_str() {
                "on" | "1" | "true" | "enable" => true,
                "off" | "0" | "false" | "disable" => false,
                _ => !cur,
            };
            state.maintenance.store(next, Ordering::Relaxed);
            let _ = state.store.set_maintenance(next).await;
            let msg_html = if next {
                "Maintenance mode is now <b>ON</b>. Only the owner can access the bot."
            } else {
                "Maintenance mode is now <b>OFF</b>. The bot is publicly accessible again."
            };
            let card = simple_card(
                ctx,
                if next { "WARN" } else { "VERIFIED" },
                "Maintenance Mode",
                msg_html,
            );
            state.bot.send_card(chat_id, Some(msg.message_id), &card).await;
        }
        "broadcast" | "fbroadcast" => {
            if !is_owner(&state.cfg, from.id) {
                return;
            }
            let arg_trim = args.trim();
            let forwarded = cmd == "fbroadcast"
                || arg_trim.eq_ignore_ascii_case("fwd")
                || arg_trim.eq_ignore_ascii_case("forward");
            let users = state.store.get_all_bot_user_ids().await;
            if users.is_empty() {
                let card = simple_card(ctx, "INFO", "Broadcast", "No bot users found yet.");
                state.bot.send_card(chat_id, Some(msg.message_id), &card).await;
                return;
            }
            if let Some(reply) = reply_to_message {
                let mode_label = if forwarded {
                    "Forwarded (with tag)"
                } else {
                    "Copy (no forward tag)"
                };
                let mut sent = 0usize;
                let mut failed = 0usize;
                for uid in &users {
                    let ok = if forwarded {
                        state.bot.forward_message(*uid, reply.chat.id, reply.message_id).await
                    } else {
                        state.bot.copy_message(*uid, reply.chat.id, reply.message_id).await
                    };
                    if ok {
                        sent += 1;
                    } else {
                        failed += 1;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(35)).await;
                }
                let card = build_broadcast_summary_card(ctx, mode_label, sent, failed, users.len());
                state.bot.send_card(chat_id, Some(msg.message_id), &card).await;
                return;
            }
            if arg_trim.is_empty() || arg_trim.eq_ignore_ascii_case("fwd") || arg_trim.eq_ignore_ascii_case("forward") {
                let card = simple_card(
                    ctx,
                    "MEGAPHONE",
                    "Broadcast Usage",
                    "Reply to any message with:<br/>• <code>/broadcast</code> — Send copy (no forward tag)<br/>• <code>/broadcast fwd</code> or <code>/fbroadcast</code> — Forward with tag<br/><br/>Or send text directly: <code>/broadcast Your message</code>",
                );
                state.bot.send_card(chat_id, Some(msg.message_id), &card).await;
                return;
            }
            let bcard = simple_card(ctx, "MEGAPHONE", &state.cfg.bot_name, &escape_html(arg_trim));
            let mut sent = 0usize;
            let mut failed = 0usize;
            for uid in &users {
                if state.bot.send_card(*uid, None, &bcard).await {
                    sent += 1;
                } else {
                    failed += 1;
                }
                tokio::time::sleep(std::time::Duration::from_millis(35)).await;
            }
            let card = build_broadcast_summary_card(ctx, "Direct Text (no tag)", sent, failed, users.len());
            state.bot.send_card(chat_id, Some(msg.message_id), &card).await;
        }
        "genkey" => {
            if !is_owner(&state.cfg, from.id) {
                return;
            }
            let mut parts = args.splitn(2, char::is_whitespace);
            let plan_id = parts.next().unwrap_or("").trim();
            let label = parts.next().unwrap_or("admin-key").trim();
            if find_plan(plan_id).is_none() {
                let card = simple_card(
                    ctx,
                    "INFO",
                    "Usage: /genkey",
                    "<code>/genkey &lt;free|starter|pro|ultra|max&gt; &lt;label&gt;</code>",
                );
                state.bot.send_card(chat_id, Some(msg.message_id), &card).await;
                return;
            }
            match state
                .store
                .create_standalone_key(label, plan_id, None, None)
                .await
            {
                Ok((gen, rec)) => {
                    let card = build_key_card(ctx, &user, Some(&rec), Some(&gen.raw_key));
                    state.bot.send_card(chat_id, Some(msg.message_id), &card).await;
                }
                Err(e) => {
                    let card = simple_card(
                        ctx,
                        "CLOSE",
                        "Key Generation Failed",
                        &format!("<code>{}</code>", escape_html(&e.to_string())),
                    );
                    state.bot.send_card(chat_id, Some(msg.message_id), &card).await;
                }
            }
        }
        "setplan" => {
            if !is_owner(&state.cfg, from.id) {
                return;
            }
            let parts: Vec<&str> = args.split_whitespace().collect();
            if parts.len() < 2 {
                let card = simple_card(
                    ctx,
                    "INFO",
                    "Usage: /setplan",
                    "<code>/setplan &lt;user_id&gt; &lt;free|starter|pro|ultra|max&gt; [days]</code>",
                );
                state.bot.send_card(chat_id, Some(msg.message_id), &card).await;
                return;
            }
            let Ok(uid) = parts[0].parse::<i64>() else {
                return;
            };
            let plan_id = parts[1];
            let days = parts.get(2).and_then(|s| s.parse::<i64>().ok()).unwrap_or(30);
            match state.store.set_user_plan(uid, plan_id, days).await {
                Ok(()) => {
                    let card = simple_card(
                        ctx,
                        "CHECK",
                        "Plan Updated",
                        &format!(
                            "User <code>{uid}</code> upgraded to <b>{}</b> ({days}d).",
                            escape_html(&plan_id.to_ascii_uppercase())
                        ),
                    );
                    state.bot.send_card(chat_id, Some(msg.message_id), &card).await;
                }
                Err(e) => {
                    let card = simple_card(
                        ctx,
                        "CLOSE",
                        "Update Failed",
                        &format!("<code>{}</code>", escape_html(&e.to_string())),
                    );
                    state.bot.send_card(chat_id, Some(msg.message_id), &card).await;
                }
            }
        }
        "revokekey" => {
            if !is_owner(&state.cfg, from.id) {
                return;
            }
            match state.store.revoke_key_by_prefix(args).await {
                Ok(n) => {
                    let card = simple_card(
                        ctx,
                        "CHECK",
                        "Revocation Complete",
                        &format!("Revoked <b>{n}</b> key(s) matching <code>{}</code>.", escape_html(args.trim())),
                    );
                    state.bot.send_card(chat_id, Some(msg.message_id), &card).await;
                }
                Err(e) => {
                    let card = simple_card(
                        ctx,
                        "WARN",
                        "Revoke Failed",
                        &format!("<code>{}</code>", escape_html(&e.to_string())),
                    );
                    state.bot.send_card(chat_id, Some(msg.message_id), &card).await;
                }
            }
        }
        _ => {}
    }
}

pub async fn handle_callback(state: Arc<AppState>, cq: TgCallbackQuery) {
    let Some(msg) = cq.message else { return };
    let data = cq.data.unwrap_or_default();
    let from = cq.from;
    let uname = from.username.as_deref().unwrap_or("");
    let (mut user, ctx) =
        load_user_and_ctx(&state, from.id, uname, &from.first_name, from.is_premium).await;
    let chat_id = msg.chat.id;
    let mid = msg.message_id;

    if state.maintenance.load(Ordering::Relaxed) && !is_owner(&state.cfg, from.id) {
        state
            .bot
            .answer_callback(&cq.id, Some("Bot is under maintenance. Owner only."), true)
            .await;
        let card = build_maintenance_card(ctx);
        state.bot.edit_card(chat_id, mid, &card).await;
        return;
    }

    match data.as_str() {
        "panel:start" => {
            state.bot.answer_callback(&cq.id, None, false).await;
            let h = state.health.fetch(false).await;
            let card = build_start_card(ctx, &state.cfg, &user, &h, is_owner(&state.cfg, from.id));
            state.bot.edit_card(chat_id, mid, &card).await;
        }
        "panel:key" => {
            state.bot.answer_callback(&cq.id, None, false).await;
            let k = state.store.get_key_by_hash(&user.key_hash).await;
            let card = build_key_card(ctx, &user, k.as_ref(), None);
            state.bot.edit_card(chat_id, mid, &card).await;
        }
        "panel:plan" => {
            state.bot.answer_callback(&cq.id, None, false).await;
            let k = state.store.get_key_by_hash(&user.key_hash).await;
            let card = build_plan_card(ctx, &user, k.as_ref());
            state.bot.edit_card(chat_id, mid, &card).await;
        }
        "panel:plans" => {
            state.bot.answer_callback(&cq.id, None, false).await;
            let card = build_plans_card(ctx, &state.cfg, &user.plan, "pro");
            state.bot.edit_card(chat_id, mid, &card).await;
        }
        s if s.starts_with("plans:open:") => {
            let plan = s.trim_start_matches("plans:open:");
            state.bot.answer_callback(&cq.id, None, false).await;
            let card = build_plans_card(ctx, &state.cfg, &user.plan, plan);
            state.bot.edit_card(chat_id, mid, &card).await;
        }
        "panel:docs" => {
            state.bot.answer_callback(&cq.id, None, false).await;
            let card = build_docs_card(ctx, &state.cfg);
            state.bot.edit_card(chat_id, mid, &card).await;
        }
        "panel:status" => {
            state.bot.answer_callback(&cq.id, Some("Refreshing..."), false).await;
            let h = state.health.fetch(true).await;
            let total_reqs = state.store.total_requests_aggregate().await;
            let card = build_status_card(ctx, &h, process_ram_mb(), total_reqs);
            state.bot.edit_card(chat_id, mid, &card).await;
        }
        "panel:settings" => {
            state.bot.answer_callback(&cq.id, None, false).await;
            let card = build_settings_card(ctx, &user);
            state.bot.edit_card(chat_id, mid, &card).await;
        }
        "plan:renew" => {
            if user.plan != "free" {
                state
                    .bot
                    .answer_callback(&cq.id, Some("Only the Free plan uses monthly self-renewal."), true)
                    .await;
                return;
            }
            match state.store.renew_free_plan(from.id).await {
                Ok(exp) => {
                    user.expires_at = Some(exp);
                    state
                        .bot
                        .answer_callback(&cq.id, Some("Free plan renewed for 30 days!"), false)
                        .await;
                    let k = state.store.get_key_by_hash(&user.key_hash).await;
                    let card = build_plan_card(ctx, &user, k.as_ref());
                    state.bot.edit_card(chat_id, mid, &card).await;
                }
                Err(e) => {
                    state
                        .bot
                        .answer_callback(&cq.id, Some(&format!("Error: {e}")), true)
                        .await;
                }
            }
        }
        "settings:renew:toggle" => {
            let next = !user.renew_notify;
            let _ = state.store.set_renew_notify(from.id, next).await;
            user.renew_notify = next;
            state
                .bot
                .answer_callback(
                    &cq.id,
                    Some(if next { "Renewal alerts ON" } else { "Renewal alerts OFF" }),
                    false,
                )
                .await;
            let card = build_settings_card(ctx, &user);
            state.bot.edit_card(chat_id, mid, &card).await;
        }
        "settings:quota:toggle" => {
            let next = !user.quota_notify;
            let _ = state.store.set_quota_notify(from.id, next).await;
            user.quota_notify = next;
            state
                .bot
                .answer_callback(
                    &cq.id,
                    Some(if next { "Quota alerts ON" } else { "Quota alerts OFF" }),
                    false,
                )
                .await;
            let card = build_settings_card(ctx, &user);
            state.bot.edit_card(chat_id, mid, &card).await;
        }
        "settings:ip:guide" => {
            state
                .bot
                .answer_callback(&cq.id, Some("Send /setip 1.2.3.4 in chat"), true)
                .await;
        }
        "settings:ip:clear" => {
            let _ = state.store.set_ip_whitelist(from.id, "").await;
            user.ip_whitelist.clear();
            state
                .bot
                .answer_callback(&cq.id, Some("IP whitelist cleared"), false)
                .await;
            let card = build_settings_card(ctx, &user);
            state.bot.edit_card(chat_id, mid, &card).await;
        }
        "panel:admin" => {
            if !is_owner(&state.cfg, from.id) {
                state
                    .bot
                    .answer_callback(&cq.id, Some("Owner only."), true)
                    .await;
                return;
            }
            state.bot.answer_callback(&cq.id, Some("Refreshed"), false).await;
            let st = state.store.admin_stats().await;
            let card = build_admin_card(ctx, &st);
            state.bot.edit_card(chat_id, mid, &card).await;
        }
        "admin:maint:toggle" => {
            if !is_owner(&state.cfg, from.id) {
                state
                    .bot
                    .answer_callback(&cq.id, Some("Owner only."), true)
                    .await;
                return;
            }
            let next = !state.maintenance.load(Ordering::Relaxed);
            state.maintenance.store(next, Ordering::Relaxed);
            let _ = state.store.set_maintenance(next).await;
            state
                .bot
                .answer_callback(
                    &cq.id,
                    Some(if next { "Maintenance ON" } else { "Maintenance OFF" }),
                    false,
                )
                .await;
            let st = state.store.admin_stats().await;
            let card = build_admin_card(ctx, &st);
            state.bot.edit_card(chat_id, mid, &card).await;
        }
        "admin:mint:pro" => {
            if !is_owner(&state.cfg, from.id) {
                state
                    .bot
                    .answer_callback(&cq.id, Some("Owner only."), true)
                    .await;
                return;
            }
            let lbl = format!("owner-mint-{}", chrono::Utc::now().timestamp() % 100_000);
            match state.store.create_standalone_key(&lbl, "pro", None, None).await {
                Ok((gen, rec)) => {
                    state
                        .bot
                        .answer_callback(&cq.id, Some("Pro key minted!"), false)
                        .await;
                    let card = build_key_card(ctx, &user, Some(&rec), Some(&gen.raw_key));
                    state.bot.edit_card(chat_id, mid, &card).await;
                }
                Err(e) => {
                    state
                        .bot
                        .answer_callback(&cq.id, Some(&format!("Error: {e}")), true)
                        .await;
                }
            }
        }
        "key:claim" | "key:rotate" => {
            if !state.cfg.force_sub_channel.is_empty() && !user.channel_joined {
                let joined = state
                    .bot
                    .is_channel_member(&state.cfg.force_sub_channel, from.id)
                    .await;
                if !joined {
                    state
                        .bot
                        .answer_callback(
                            &cq.id,
                            Some("Please join our updates channel first!"),
                            true,
                        )
                        .await;
                    let h = state.health.fetch(false).await;
                    let card = build_start_card(ctx, &state.cfg, &user, &h, is_owner(&state.cfg, from.id));
                    state.bot.edit_card(chat_id, mid, &card).await;
                    return;
                }
                let _ = state.store.set_channel_joined(from.id, true).await;
                user.channel_joined = true;
            }

            let label = if !uname.is_empty() {
                format!("tg:@{uname} ({})", from.id)
            } else {
                format!("tg:{}", from.id)
            };
            match state
                .store
                .issue_or_rotate_key(from.id, &label, &user.plan)
                .await
            {
                Ok((gen, rec)) => {
                    let msg_toast = if data == "key:rotate" {
                        "New key minted! Previous key revoked."
                    } else {
                        "API key ready!"
                    };
                    state.bot.answer_callback(&cq.id, Some(msg_toast), false).await;
                    user.key_prefix = gen.key_prefix.clone();
                    user.key_hash = gen.key_hash.clone();
                    user.has_key = true;
                    let card = build_key_card(ctx, &user, Some(&rec), Some(&gen.raw_key));
                    state.bot.edit_card(chat_id, mid, &card).await;
                }
                Err(e) => {
                    state
                        .bot
                        .answer_callback(&cq.id, Some(&format!("Error: {e}")), true)
                        .await;
                }
            }
        }
        "key:revoke:ask" => {
            state.bot.answer_callback(&cq.id, None, false).await;
            let card = build_revoke_confirm_card(ctx, &user.key_prefix);
            state.bot.edit_card(chat_id, mid, &card).await;
        }
        "key:revoke:yes" => {
            if !user.key_hash.is_empty() {
                let _ = state.store.revoke_key_by_hash(&user.key_hash).await;
            }
            state
                .bot
                .answer_callback(&cq.id, Some("API key revoked."), false)
                .await;
            let k = state.store.get_key_by_hash(&user.key_hash).await;
            let card = build_key_card(ctx, &user, k.as_ref(), None);
            state.bot.edit_card(chat_id, mid, &card).await;
        }
        _ => {
            state.bot.answer_callback(&cq.id, None, false).await;
        }
    }
}

fn simple_card(ctx: EmojiCtx, icon: &str, title: &str, body_html: &str) -> RichCard {
    let rich_html = format!(
        "<h3>{} {}</h3><p>{body_html}</p>",
        ctx.icon(icon),
        escape_html(title)
    );
    let fallback_html = format!(
        "{} <b>{}</b>\n{body_html}",
        ctx.icon(icon),
        escape_html(title)
    );
    RichCard {
        rich_html,
        fallback_html,
        buttons: vec![vec![RichButton::cb(
            ctx,
            Some("BACK"),
            "Back",
            "panel:start",
            Some(BtnStyle::Primary),
        )]],
        premium_used: ctx.premium,
    }
}

fn parse_command_for_bot<'a>(text: &'a str, bot_username: &str) -> Option<(String, &'a str, bool)> {
    let trimmed = text.trim();
    let rest = trimmed.strip_prefix('/')?;
    let (head, args) = match rest.split_once(char::is_whitespace) {
        Some((h, a)) => (h, a.trim()),
        None => (rest, ""),
    };
    let mut parts = head.splitn(2, '@');
    let cmd = parts.next()?.trim().to_ascii_lowercase();
    if cmd.is_empty() {
        return None;
    }
    let targeted_this_bot = match parts.next() {
        Some(target) if !target.trim().is_empty() => {
            let me = bot_username.trim_start_matches('@');
            if !target.trim().eq_ignore_ascii_case(me) {
                return None;
            }
            true
        }
        _ => false,
    };
    Some((cmd, args, targeted_this_bot))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bot_commands() {
        assert_eq!(
            parse_command_for_bot("/start", "Apiveloxai"),
            Some(("start".into(), "", false))
        );
        assert_eq!(
            parse_command_for_bot("/setplan@Apiveloxai 123 ultra 30", "Apiveloxai"),
            Some(("setplan".into(), "123 ultra 30", true))
        );
        assert_eq!(
            parse_command_for_bot("/play@OtherMusicBot espresso", "Apiveloxai"),
            None
        );
        assert_eq!(parse_command_for_bot("plain text", "Apiveloxai"), None);
        assert_eq!(extract_bot_mention_query("@Apiveloxbot", "Apiveloxbot"), Some("".into()));
        assert_eq!(extract_bot_mention_query("@Apiveloxbot hi", "Apiveloxbot"), Some("hi".into()));
        assert_eq!(extract_bot_mention_query("@apiveloxbot api docs", "Apiveloxbot"), Some("api docs".into()));
        assert_eq!(extract_bot_mention_query("hello world", "Apiveloxbot"), None);
    }
}
