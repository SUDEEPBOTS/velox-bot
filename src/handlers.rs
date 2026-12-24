//! Command & callback router for Velox API Bot.

use crate::bot_api::{BotApi, BtnStyle, RichButton, RichCard, TgCallbackQuery, TgMessage};
use crate::config::{find_plan, AppConfig};
use crate::d1::{BotUserRecord, Store};
use crate::health::HealthProbe;
use crate::ui::emoji::{escape_html, EmojiCtx};
use crate::ui::rich::{
    build_admin_card, build_docs_card, build_help_card, build_key_card, build_plan_card,
    build_plans_card, build_revoke_confirm_card, build_settings_card, build_start_card,
    build_status_card,
};
use std::sync::Arc;
use tracing::info;

#[derive(Clone)]
pub struct AppState {
    pub cfg: AppConfig,
    pub store: Store,
    pub health: HealthProbe,
    pub bot: BotApi,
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

pub async fn handle_message(state: Arc<AppState>, msg: TgMessage) {
    let Some(from) = msg.from else { return };
    if from.is_bot {
        return;
    }
    let text = msg.text.unwrap_or_default();
    let Some((cmd, args)) = parse_command(&text) else {
        return;
    };
    let chat_id = msg.chat.id;
    let uname = from.username.as_deref().unwrap_or("");
    let (user, ctx) = load_user_and_ctx(&state, from.id, uname, &from.first_name, from.is_premium).await;

    info!("CMD user={} cmd=/{}", from.id, cmd);

    match cmd.as_str() {
        "start" => {
            let h = state.health.fetch(false).await;
            let card = build_start_card(ctx, &state.cfg, &user, &h, is_owner(&state.cfg, from.id));
            state.bot.send_card(chat_id, Some(msg.message_id), &card).await;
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
            let card = build_status_card(ctx, &state.cfg, &h, state.store.is_d1());
            state.bot.send_card(chat_id, Some(msg.message_id), &card).await;
        }
        "settings" => {
            let card = build_settings_card(ctx, user.emoji_mode);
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
            state.bot.answer_callback(&cq.id, Some("Refreshing edge probe..."), false).await;
            let h = state.health.fetch(true).await;
            let card = build_status_card(ctx, &state.cfg, &h, state.store.is_d1());
            state.bot.edit_card(chat_id, mid, &card).await;
        }
        "panel:settings" => {
            state.bot.answer_callback(&cq.id, None, false).await;
            let card = build_settings_card(ctx, user.emoji_mode);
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
        "settings:emoji:cycle" => {
            let next = user.emoji_mode.next();
            let _ = state.store.set_emoji_mode(from.id, next).await;
            user.emoji_mode = next;
            let new_ctx = EmojiCtx::new(next.should_use_premium(from.is_premium));
            state
                .bot
                .answer_callback(&cq.id, Some(&format!("Emojis: {}", next.label())), false)
                .await;
            let card = build_settings_card(new_ctx, next);
            state.bot.edit_card(chat_id, mid, &card).await;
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

fn parse_command(text: &str) -> Option<(String, &str)> {
    let trimmed = text.trim();
    let rest = trimmed.strip_prefix('/')?;
    let (head, args) = match rest.split_once(char::is_whitespace) {
        Some((h, a)) => (h, a.trim()),
        None => (rest, ""),
    };
    let cmd = head.split('@').next()?.trim().to_ascii_lowercase();
    if cmd.is_empty() {
        return None;
    }
    Some((cmd, args))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bot_commands() {
        assert_eq!(parse_command("/start"), Some(("start".into(), "")));
        assert_eq!(
            parse_command("/setplan@VeloxAPIBot 123 ultra 30"),
            Some(("setplan".into(), "123 ultra 30"))
        );
        assert_eq!(parse_command("plain text"), None);
    }
}
