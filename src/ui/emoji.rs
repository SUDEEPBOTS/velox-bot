//! Curated 3-pack Telegram Premium Custom Emoji registry:
//! - `Musiciconis`
//! - `StatusPackNew`
//! - `SoLo_HaMiD`

use once_cell::sync::Lazy;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy)]
pub struct EmojiEntry {
    pub id: &'static str,
    pub fallback: &'static str,
    pub pack: &'static str,
}

pub static EMOJI_MAP: Lazy<HashMap<&'static str, EmojiEntry>> = Lazy::new(|| {
    let mut m = HashMap::with_capacity(64);
    let mut ins = |k: &'static str, id: &'static str, fallback: &'static str, pack: &'static str| {
        m.insert(k, EmojiEntry { id, fallback, pack });
    };

    // ── SoLo_HaMiD pack ───────────────────────────────────────────
    ins("BOLT", "5085022089103016925", "⚡", "SoLo_HaMiD");
    ins("SPARKLES", "5104960787579929462", "✨", "SoLo_HaMiD");
    ins("STOP", "5134537521518085000", "⏹", "SoLo_HaMiD");
    ins("SETTINGS", "4904936030232117798", "⚙️", "SoLo_HaMiD");
    ins("CHAT", "5116468787377341336", "💬", "SoLo_HaMiD");
    ins("LOCK", "4904500559203009298", "🔒", "SoLo_HaMiD");
    ins("CHECK_ALT", "5084979757905347540", "✅", "SoLo_HaMiD");

    // ── StatusPackNew pack ────────────────────────────────────────
    ins("CHECK", "5406690851533370477", "✅", "StatusPackNew");
    ins("WARN", "5408943604829794451", "⚠️", "StatusPackNew");
    ins("MUSIC", "5409025823388741707", "🎵", "StatusPackNew");
    ins("FIRE", "5409127373595487294", "🔥", "StatusPackNew");
    ins("STAR", "5409271925014801629", "🌟", "StatusPackNew");
    ins("REFRESH", "5408891085969700325", "🔄", "StatusPackNew");
    ins("USER", "5408846628763217930", "👤", "StatusPackNew");
    ins("UNLOCK", "5409320020058584473", "🔓", "StatusPackNew");
    ins("TRASH", "5408832111773757273", "🗑", "StatusPackNew");
    ins("GEAR", "5408910121264756249", "⚙", "StatusPackNew");
    ins("SEND", "5409218053240008318", "✈️", "StatusPackNew");
    ins("NEW", "5409344230789232321", "🆕", "StatusPackNew");
    ins("PLUS", "5408947088048271132", "➕", "StatusPackNew");
    ins("BOX", "5409380072291316349", "📦", "StatusPackNew");
    ins("DOT_WHITE", "5409037625958872144", "⚪️", "StatusPackNew");

    // ── Musiciconis pack ──────────────────────────────────────────
    ins("PLAY", "6066663132623807248", "▶️", "Musiciconis");
    ins("HEADPHONES", "6069022186360807592", "🎧", "Musiciconis");
    ins("SLIDERS", "6068611501587964858", "🎚️", "Musiciconis");
    ins("EQUALIZER", "6066421922965496337", "📊", "Musiciconis");
    ins("VIDEO", "6066909517717709517", "🎬", "Musiciconis");
    ins("LOOP", "6066811193031402055", "🔁", "Musiciconis");
    ins("CLOSE", "6066466053754463286", "❌", "Musiciconis");
    ins("SEARCH", "6066390569704240313", "🔎", "Musiciconis");
    ins("BACK", "6066773689376974660", "⬅️", "Musiciconis");
    ins("NEXT", "6068977707679491244", "➡️", "Musiciconis");
    ins("BOT", "6066465456754009142", "🤖", "Musiciconis");
    ins("USERS", "6069153556525490415", "👥", "Musiciconis");
    ins("MEGAPHONE", "6066739479962462015", "📣", "Musiciconis");
    ins("BROADCAST", "6066731577222636252", "📡", "Musiciconis");
    ins("INFO", "6066810230958727559", "ℹ️", "Musiciconis");
    ins("CROWN", "6066440932490748910", "👑", "Musiciconis");
    ins("SHIELD", "6069034461377341161", "🛡️", "Musiciconis");
    ins("DIAMOND", "6066369953861217466", "💎", "Musiciconis");
    ins("TIMER", "6068633259892285750", "⏱️", "Musiciconis");
    ins("STATS", "6068970977465738321", "📊", "Musiciconis");
    ins("CPU", "6066457717222940664", "🖥️", "Musiciconis");
    ins("DB", "6066620191540781859", "💾", "Musiciconis");
    ins("PING", "6066539334486466977", "📶", "Musiciconis");
    ins("VERIFIED", "6068908631720468739", "✅", "Musiciconis");
    ins("KEY", "6066687386304128094", "🔑", "Musiciconis");
    ins("OK_CHECK", "6066673363235906350", "✅", "Musiciconis");

    m
});

#[derive(Debug, Clone, Copy)]
pub struct EmojiCtx {
    pub premium: bool,
}

impl EmojiCtx {
    pub const fn new(premium: bool) -> Self {
        Self { premium }
    }

    pub fn icon(&self, key: &str) -> String {
        match EMOJI_MAP.get(key) {
            Some(entry) if self.premium => format!(
                "<tg-emoji emoji-id=\"{}\">{}</tg-emoji>",
                entry.id, entry.fallback
            ),
            Some(entry) => entry.fallback.to_string(),
            None => "•".to_string(),
        }
    }

    pub fn button_id(&self, key: &str) -> Option<&'static str> {
        if self.premium {
            EMOJI_MAP.get(key).map(|e| e.id)
        } else {
            None
        }
    }
}

pub fn escape_html(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn format_num(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

pub fn format_uptime(secs: u64) -> String {
    let d = secs / 86_400;
    let h = (secs % 86_400) / 3_600;
    let m = (secs % 3_600) / 60;
    if d > 0 {
        format!("{d}d {h}h {m}m")
    } else if h > 0 {
        format!("{h}h {m}m")
    } else {
        format!("{m}m {}s", secs % 60)
    }
}

pub fn progress_bar(used: u64, limit: u64, width: usize) -> String {
    if limit == 0 {
        return "Unlimited".to_string();
    }
    let ratio = (used as f64 / limit as f64).clamp(0.0, 1.0);
    let filled = (ratio * width as f64).round() as usize;
    let pct = (ratio * 100.0).round() as u32;
    let mut bar = String::with_capacity(width * 3 + 8);
    for i in 0..width {
        bar.push(if i < filled { '▓' } else { '░' });
    }
    format!("{bar} {pct}%")
}

#[allow(dead_code)]
pub fn small_caps(input: &str) -> String {
    input
        .chars()
        .map(|c| match c.to_ascii_lowercase() {
            'a' => 'ᴀ',
            'b' => 'ʙ',
            'c' => 'ᴄ',
            'd' => 'ᴅ',
            'e' => 'ᴇ',
            'f' => 'ꜰ',
            'g' => 'ɢ',
            'h' => 'ʜ',
            'i' => 'ɪ',
            'j' => 'ᴊ',
            'k' => 'ᴋ',
            'l' => 'ʟ',
            'm' => 'ᴍ',
            'n' => 'ɴ',
            'o' => 'ᴏ',
            'p' => 'ᴘ',
            'q' => 'ǫ',
            'r' => 'ʀ',
            's' => 's',
            't' => 'ᴛ',
            'u' => 'ᴜ',
            'v' => 'ᴠ',
            'w' => 'ᴡ',
            'x' => 'x',
            'y' => 'ʏ',
            'z' => 'ᴢ',
            _ => c,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_numbers_and_progress() {
        assert_eq!(format_num(150000), "150,000");
        assert_eq!(format_num(750), "750");
        assert_eq!(progress_bar(50, 100, 10), "▓▓▓▓▓░░░░░ 50%");
        assert_eq!(progress_bar(10, 0, 10), "Unlimited");
    }

    #[test]
    fn adaptive_emoji_renders() {
        assert!(EmojiCtx::new(true).icon("BOLT").contains("<tg-emoji"));
        assert_eq!(EmojiCtx::new(false).icon("BOLT"), "⚡");
    }
}
