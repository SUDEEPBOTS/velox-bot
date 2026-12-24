//! Telegram Bot API 10.1 client with native `sendRichMessage`, `editMessageText`
//! (`rich_message`), colored inline buttons, `copy_text`, and automatic graceful fallback
//! to standard HTML + plain Unicode emojis if a client or bot account rejects rich tags.

use crate::ui::emoji::EmojiCtx;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;
use tracing::warn;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BtnStyle {
    Primary,
    Success,
    Danger,
}

impl BtnStyle {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Primary => "primary",
            Self::Success => "success",
            Self::Danger => "danger",
        }
    }
}

#[derive(Debug, Clone)]
pub struct RichButton {
    pub text: String,
    pub callback_data: Option<String>,
    pub url: Option<String>,
    pub copy_text: Option<String>,
    pub style: Option<BtnStyle>,
    pub icon_custom_emoji_id: Option<String>,
}

impl RichButton {
    pub fn cb(
        ctx: EmojiCtx,
        emoji_key: Option<&str>,
        label: impl Into<String>,
        data: impl Into<String>,
        style: Option<BtnStyle>,
    ) -> Self {
        let icon_id = emoji_key.and_then(|k| ctx.button_id(k)).map(str::to_string);
        Self {
            text: label.into(),
            callback_data: Some(data.into()),
            url: None,
            copy_text: None,
            style,
            icon_custom_emoji_id: icon_id,
        }
    }

    pub fn url(
        ctx: EmojiCtx,
        emoji_key: Option<&str>,
        label: impl Into<String>,
        href: impl Into<String>,
        style: Option<BtnStyle>,
    ) -> Self {
        let icon_id = emoji_key.and_then(|k| ctx.button_id(k)).map(str::to_string);
        Self {
            text: label.into(),
            callback_data: None,
            url: Some(href.into()),
            copy_text: None,
            style,
            icon_custom_emoji_id: icon_id,
        }
    }

    pub fn copy(
        ctx: EmojiCtx,
        emoji_key: Option<&str>,
        label: impl Into<String>,
        secret: impl Into<String>,
        style: Option<BtnStyle>,
    ) -> Self {
        let icon_id = emoji_key.and_then(|k| ctx.button_id(k)).map(str::to_string);
        Self {
            text: label.into(),
            callback_data: None,
            url: None,
            copy_text: Some(secret.into()),
            style,
            icon_custom_emoji_id: icon_id,
        }
    }

    fn to_json(&self, include_icon: bool) -> Value {
        let mut obj = json!({ "text": self.text });
        let map = obj.as_object_mut().unwrap();
        if let Some(cb) = &self.callback_data {
            map.insert("callback_data".into(), Value::String(cb.clone()));
        }
        if let Some(u) = &self.url {
            map.insert("url".into(), Value::String(u.clone()));
        }
        if let Some(cp) = &self.copy_text {
            map.insert("copy_text".into(), json!({ "text": cp }));
        }
        if let Some(st) = &self.style {
            map.insert("style".into(), Value::String(st.as_str().to_string()));
        }
        if include_icon {
            if let Some(id) = &self.icon_custom_emoji_id {
                map.insert("icon_custom_emoji_id".into(), Value::String(id.clone()));
            }
        }
        obj
    }
}

pub type Keyboard = Vec<Vec<RichButton>>;

#[derive(Debug, Clone)]
pub struct RichCard {
    /// Bot API 10.1 Rich Message HTML (`<table>`, `<details>`, `<input type="checkbox">`,
    /// `<tg-button-row>`, `<mark>`, `<pre><code>`, `<tg-emoji>`, etc.).
    pub rich_html: String,
    /// Clean fallback HTML for standard `sendMessage` if `sendRichMessage` is unavailable.
    pub fallback_html: String,
    pub buttons: Keyboard,
    pub premium_used: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TgUser {
    pub id: i64,
    #[serde(default)]
    pub is_bot: bool,
    #[serde(default)]
    pub first_name: String,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub is_premium: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TgChat {
    pub id: i64,
    #[serde(default)]
    pub r#type: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TgMessage {
    pub message_id: i64,
    pub chat: TgChat,
    pub from: Option<TgUser>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub guest_query_id: Option<String>,
    #[serde(default)]
    pub reply_to_message: Option<Box<TgMessage>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TgCallbackQuery {
    pub id: String,
    pub from: TgUser,
    pub message: Option<TgMessage>,
    #[serde(default)]
    pub data: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TgUpdate {
    pub update_id: i64,
    pub message: Option<TgMessage>,
    pub guest_message: Option<TgMessage>,
    pub callback_query: Option<TgCallbackQuery>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TgChatMember {
    #[serde(default)]
    pub status: String,
}

#[derive(Debug, Serialize)]
pub struct BotCommandSpec {
    pub command: &'static str,
    pub description: &'static str,
}

#[derive(Clone)]
pub struct BotApi {
    http: Client,
    base_url: String,
}

impl BotApi {
    pub fn new(token: &str) -> Self {
        Self {
            http: Client::builder()
                .timeout(Duration::from_secs(40))
                .tcp_nodelay(true)
                .build()
                .expect("reqwest bot client"),
            base_url: format!("https://api.telegram.org/bot{}", token.trim()),
        }
    }

    async fn call_raw(&self, method: &str, payload: &Value) -> (bool, Value, String) {
        let url = format!("{}/{method}", self.base_url);
        let resp = match self.http.post(&url).json(payload).send().await {
            Ok(r) => r,
            Err(e) => return (false, Value::Null, e.to_string()),
        };
        let body: Value = match resp.json().await {
            Ok(v) => v,
            Err(e) => return (false, Value::Null, e.to_string()),
        };
        let ok = body.get("ok").and_then(Value::as_bool).unwrap_or(false);
        let desc = body
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let result = body.get("result").cloned().unwrap_or(Value::Null);
        (ok, result, desc)
    }

    pub async fn get_me(&self) -> anyhow::Result<TgUser> {
        let (ok, res, desc) = self.call_raw("getMe", &json!({})).await;
        if !ok {
            return Err(anyhow::anyhow!("getMe failed: {desc}"));
        }
        Ok(serde_json::from_value(res)?)
    }

    pub async fn set_my_commands(&self, commands: &[BotCommandSpec]) -> anyhow::Result<()> {
        let (ok, _, desc) = self
            .call_raw("setMyCommands", &json!({ "commands": commands }))
            .await;
        if !ok {
            warn!("setMyCommands failed: {desc}");
        }
        Ok(())
    }

    pub async fn get_updates(&self, offset: i64, timeout: u64) -> anyhow::Result<Vec<TgUpdate>> {
        let (ok, res, desc) = self
            .call_raw(
                "getUpdates",
                &json!({
                    "offset": offset,
                    "timeout": timeout,
                    "allowed_updates": ["message", "guest_message", "callback_query"]
                }),
            )
            .await;
        if !ok {
            return Err(anyhow::anyhow!("getUpdates failed: {desc}"));
        }
        Ok(serde_json::from_value(res)?)
    }

    /// Reply to a Ghost Mode mention (`guest_message`) using `answerGuestQuery`,
    /// returning `SentGuestMessage.inline_message_id` when available so we can stream
    /// a `✨ Thinking…` placeholder and then edit it in-place with the final Rich Message.
    pub async fn answer_guest_query(
        &self,
        guest_query_id: &str,
        title: &str,
        card: &RichCard,
    ) -> Option<String> {
        // 1. Try Rich Message with premium emojis
        if let Ok(imid) = self
            .try_answer_guest_rich(
                guest_query_id,
                title,
                &card.rich_html,
                &card.buttons,
                card.premium_used,
            )
            .await
        {
            return imid;
        }
        // 2. Retry Rich Message stripped of custom emojis
        if card.premium_used {
            let stripped = strip_tg_emoji_tags(&card.rich_html);
            if let Ok(imid) = self
                .try_answer_guest_rich(guest_query_id, title, &stripped, &card.buttons, false)
                .await
            {
                return imid;
            }
        }
        // 3. Final HTML message fallback
        let fb = strip_tg_emoji_tags(&card.fallback_html);
        let mut result = json!({
            "type": "article",
            "id": format!("vg-{}", chrono::Utc::now().timestamp_millis()),
            "title": title,
            "input_message_content": {
                "message_text": fb,
                "parse_mode": "HTML",
                "link_preview_options": { "is_disabled": true }
            }
        });
        if !card.buttons.is_empty() {
            result["reply_markup"] = encode_keyboard(&card.buttons, false);
        }
        let (ok, res, desc) = self
            .call_raw(
                "answerGuestQuery",
                &json!({
                    "guest_query_id": guest_query_id,
                    "result": result
                }),
            )
            .await;
        if !ok {
            warn!("answerGuestQuery fallback failed: {desc}");
            return None;
        }
        res.get("inline_message_id")
            .and_then(Value::as_str)
            .map(str::to_string)
    }

    async fn try_answer_guest_rich(
        &self,
        guest_query_id: &str,
        title: &str,
        rich_html: &str,
        buttons: &Keyboard,
        include_icons: bool,
    ) -> Result<Option<String>, String> {
        let mut result = json!({
            "type": "article",
            "id": format!("vgr-{}", chrono::Utc::now().timestamp_millis()),
            "title": title,
            "input_message_content": {
                "rich_message": { "html": rich_html }
            }
        });
        if !buttons.is_empty() {
            result["reply_markup"] = encode_keyboard(buttons, include_icons);
        }
        let (ok, res, desc) = self
            .call_raw(
                "answerGuestQuery",
                &json!({
                    "guest_query_id": guest_query_id,
                    "result": result
                }),
            )
            .await;
        if !ok {
            warn!("answerGuestQuery rich failed (icons={include_icons}): {desc}");
            return Err(desc);
        }
        Ok(res
            .get("inline_message_id")
            .and_then(Value::as_str)
            .map(str::to_string))
    }

    pub async fn is_channel_member(&self, channel: &str, user_id: i64) -> bool {
        if channel.trim().is_empty() {
            return true;
        }
        let (ok, res, desc) = self
            .call_raw(
                "getChatMember",
                &json!({
                    "chat_id": channel.trim(),
                    "user_id": user_id,
                }),
            )
            .await;
        if !ok {
            warn!("getChatMember({channel}, {user_id}) warning: {desc}");
            return false;
        }
        let member: TgChatMember = match serde_json::from_value(res) {
            Ok(m) => m,
            Err(_) => return false,
        };
        matches!(
            member.status.as_str(),
            "creator" | "administrator" | "member" | "restricted"
        )
    }

    pub async fn copy_message(&self, chat_id: i64, from_chat_id: i64, message_id: i64) -> bool {
        let (ok, _, _) = self
            .call_raw(
                "copyMessage",
                &json!({
                    "chat_id": chat_id,
                    "from_chat_id": from_chat_id,
                    "message_id": message_id,
                }),
            )
            .await;
        ok
    }

    pub async fn forward_message(&self, chat_id: i64, from_chat_id: i64, message_id: i64) -> bool {
        let (ok, _, _) = self
            .call_raw(
                "forwardMessage",
                &json!({
                    "chat_id": chat_id,
                    "from_chat_id": from_chat_id,
                    "message_id": message_id,
                }),
            )
            .await;
        ok
    }

    pub async fn answer_callback(
        &self,
        callback_query_id: &str,
        text: Option<&str>,
        show_alert: bool,
    ) {
        let mut payload = json!({
            "callback_query_id": callback_query_id,
            "show_alert": show_alert,
        });
        if let Some(t) = text {
            payload["text"] = Value::String(t.to_string());
        }
        let _ = self.call_raw("answerCallbackQuery", &payload).await;
    }

    pub async fn send_card_get_id(
        &self,
        chat_id: i64,
        reply_to: Option<i64>,
        card: &RichCard,
    ) -> Option<i64> {
        // 1. Bot API 10.1 sendRichMessage with premium emojis
        if let Ok(mid) = self
            .try_send_rich_id(chat_id, reply_to, &card.rich_html, &card.buttons, card.premium_used)
            .await
        {
            return mid;
        }
        // 2. Retry stripped of custom emojis
        if card.premium_used {
            let stripped = strip_tg_emoji_tags(&card.rich_html);
            if let Ok(mid) = self
                .try_send_rich_id(chat_id, reply_to, &stripped, &card.buttons, false)
                .await
            {
                return mid;
            }
        }
        // 3. Fallback standard sendMessage HTML
        let fb = strip_tg_emoji_tags(&card.fallback_html);
        let mut payload = json!({
            "chat_id": chat_id,
            "text": fb,
            "parse_mode": "HTML",
            "link_preview_options": { "is_disabled": true },
        });
        if let Some(mid) = reply_to {
            payload["reply_parameters"] = json!({ "message_id": mid });
        }
        if !card.buttons.is_empty() {
            payload["reply_markup"] = encode_keyboard(&card.buttons, false);
        }
        let (ok, res, desc) = self.call_raw("sendMessage", &payload).await;
        if !ok {
            warn!("sendMessage fallback failed: {desc}");
            return None;
        }
        res.get("message_id").and_then(Value::as_i64)
    }

    pub async fn send_card(&self, chat_id: i64, reply_to: Option<i64>, card: &RichCard) -> bool {
        self.send_card_get_id(chat_id, reply_to, card).await.is_some()
    }

    /// Edit an inline / guest message by `inline_message_id` using Bot API 10.1 `rich_message`.
    pub async fn edit_inline_card(&self, inline_message_id: &str, card: &RichCard) -> bool {
        let mut payload = json!({
            "inline_message_id": inline_message_id,
            "rich_message": { "html": card.rich_html },
        });
        if !card.buttons.is_empty() {
            payload["reply_markup"] = encode_keyboard(&card.buttons, card.premium_used);
        }
        let (ok, _, desc) = self.call_raw("editMessageText", &payload).await;
        if ok || desc.contains("message is not modified") {
            return true;
        }
        if card.premium_used {
            let stripped = strip_tg_emoji_tags(&card.rich_html);
            let mut p2 = json!({
                "inline_message_id": inline_message_id,
                "rich_message": { "html": stripped },
            });
            if !card.buttons.is_empty() {
                p2["reply_markup"] = encode_keyboard(&card.buttons, false);
            }
            let (ok2, _, _) = self.call_raw("editMessageText", &p2).await;
            if ok2 {
                return true;
            }
        }
        let fb = strip_tg_emoji_tags(&card.fallback_html);
        let mut p3 = json!({
            "inline_message_id": inline_message_id,
            "text": fb,
            "parse_mode": "HTML",
            "link_preview_options": { "is_disabled": true },
        });
        if !card.buttons.is_empty() {
            p3["reply_markup"] = encode_keyboard(&card.buttons, false);
        }
        let (ok3, _, desc3) = self.call_raw("editMessageText", &p3).await;
        if !ok3 && !desc3.contains("message is not modified") {
            warn!("edit_inline_card fallback failed: {desc3}");
        }
        ok3
    }

    pub async fn edit_card(&self, chat_id: i64, message_id: i64, card: &RichCard) {
        // 1. Try Bot API 10.1 editMessageText with rich_message
        match self
            .try_edit_rich(chat_id, message_id, &card.rich_html, &card.buttons, card.premium_used)
            .await
        {
            Ok(()) => return,
            Err(desc) if desc.contains("message is not modified") => return,
            Err(_) => {}
        }
        // 2. Retry editMessageText rich_message without custom emojis
        if card.premium_used {
            let stripped = strip_tg_emoji_tags(&card.rich_html);
            match self
                .try_edit_rich(chat_id, message_id, &stripped, &card.buttons, false)
                .await
            {
                Ok(()) => return,
                Err(desc) if desc.contains("message is not modified") => return,
                Err(_) => {}
            }
        }
        // 3. Fallback standard editMessageText HTML
        let fb = strip_tg_emoji_tags(&card.fallback_html);
        let mut payload = json!({
            "chat_id": chat_id,
            "message_id": message_id,
            "text": fb,
            "parse_mode": "HTML",
            "link_preview_options": { "is_disabled": true },
        });
        if !card.buttons.is_empty() {
            payload["reply_markup"] = encode_keyboard(&card.buttons, false);
        }
        let (ok, _, desc) = self.call_raw("editMessageText", &payload).await;
        if !ok && !desc.contains("message is not modified") {
            warn!("editMessageText fallback failed: {desc}");
        }
    }

    async fn try_send_rich_id(
        &self,
        chat_id: i64,
        reply_to: Option<i64>,
        rich_html: &str,
        buttons: &Keyboard,
        include_icons: bool,
    ) -> Result<Option<i64>, String> {
        let mut payload = json!({
            "chat_id": chat_id,
            "rich_message": { "html": rich_html },
        });
        if let Some(mid) = reply_to {
            payload["reply_parameters"] = json!({ "message_id": mid });
        }
        if !buttons.is_empty() {
            payload["reply_markup"] = encode_keyboard(buttons, include_icons);
        }
        let (ok, res, desc) = self.call_raw("sendRichMessage", &payload).await;
        if ok {
            Ok(res.get("message_id").and_then(Value::as_i64))
        } else {
            warn!("sendRichMessage failed (icons={include_icons}): {desc}");
            Err(desc)
        }
    }

    async fn try_edit_rich(
        &self,
        chat_id: i64,
        message_id: i64,
        rich_html: &str,
        buttons: &Keyboard,
        include_icons: bool,
    ) -> Result<(), String> {
        let mut payload = json!({
            "chat_id": chat_id,
            "message_id": message_id,
            "rich_message": { "html": rich_html },
        });
        if !buttons.is_empty() {
            payload["reply_markup"] = encode_keyboard(buttons, include_icons);
        }
        let (ok, _, desc) = self.call_raw("editMessageText", &payload).await;
        if ok {
            Ok(())
        } else {
            if !desc.contains("message is not modified") {
                warn!("editMessageText rich_message failed (icons={include_icons}): {desc}");
            }
            Err(desc)
        }
    }
}

fn encode_keyboard(rows: &Keyboard, include_icons: bool) -> Value {
    let encoded: Vec<Vec<Value>> = rows
        .iter()
        .map(|row| row.iter().map(|b| b.to_json(include_icons)).collect())
        .collect();
    json!({ "inline_keyboard": encoded })
}

/// Strip `<tg-emoji emoji-id="...">fallback</tg-emoji>` down to `fallback`.
pub fn strip_tg_emoji_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find("<tg-emoji") {
        out.push_str(&rest[..start]);
        let after_open = &rest[start..];
        let Some(gt) = after_open.find('>') else {
            out.push_str(after_open);
            return out;
        };
        let content = &after_open[gt + 1..];
        let Some(close) = content.find("</tg-emoji>") else {
            out.push_str(content);
            return out;
        };
        out.push_str(&content[..close]);
        rest = &content[close + "</tg-emoji>".len()..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_tg_emoji_leaving_unicode_fallback() {
        let s = r#"<tg-emoji emoji-id="5085022089103016925">⚡</tg-emoji> <b>Velox</b>"#;
        assert_eq!(strip_tg_emoji_tags(s), "⚡ <b>Velox</b>");
    }
}
