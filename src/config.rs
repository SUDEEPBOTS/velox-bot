//! Runtime configuration and Velox API plan catalog.

use anyhow::{anyhow, Result};
use std::env;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmojiMode {
    Auto,
    Premium,
    Standard,
}

impl EmojiMode {
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "premium" | "on" | "yes" | "true" => Self::Premium,
            "standard" | "plain" | "unicode" | "off" | "no" | "false" => Self::Standard,
            _ => Self::Auto,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Premium => "premium",
            Self::Standard => "standard",
        }
    }

    #[allow(dead_code)]
    pub fn label(&self) -> &'static str {
        match self {
            Self::Auto => "Auto (Adaptive)",
            Self::Premium => "Premium",
            Self::Standard => "Standard",
        }
    }

    pub fn next(&self) -> Self {
        match self {
            Self::Auto => Self::Premium,
            Self::Premium => Self::Standard,
            Self::Standard => Self::Auto,
        }
    }

    pub fn should_use_premium(&self, user_is_premium: bool) -> bool {
        match self {
            Self::Auto => user_is_premium,
            Self::Premium => true,
            Self::Standard => false,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PlanSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub tier: &'static str,
    pub rpm: u64,
    pub rpd: u64,
    pub rpw: Option<u64>,
    pub duration: &'static str,
    pub price_inr: &'static str,
    pub price_usd: &'static str,
    pub platforms: &'static str,
    pub badge: &'static str,
    pub highlight: &'static str,
}

pub const PLANS: &[PlanSpec] = &[
    PlanSpec {
        id: "free",
        name: "Free",
        tier: "Standard",
        rpm: 20,
        rpd: 750,
        rpw: None,
        duration: "Lifetime",
        price_inr: "₹0",
        price_usd: "$0",
        platforms: "All Platforms",
        badge: "STARTER",
        highlight: "Instant free key to test endpoints & build prototypes.",
    },
    PlanSpec {
        id: "starter",
        name: "Starter",
        tier: "Developer",
        rpm: 75,
        rpd: 10_000,
        rpw: Some(60_000),
        duration: "30 Days",
        price_inr: "₹149",
        price_usd: "$2.5",
        platforms: "All Platforms",
        badge: "POPULAR",
        highlight: "Ideal for small music bots and personal automations.",
    },
    PlanSpec {
        id: "pro",
        name: "Pro",
        tier: "Premium",
        rpm: 150,
        rpd: 25_000,
        rpw: Some(150_000),
        duration: "30 Days",
        price_inr: "₹298",
        price_usd: "$5",
        platforms: "All Platforms",
        badge: "BEST VALUE",
        highlight: "Fast edge caching with priority stream resolution.",
    },
    PlanSpec {
        id: "ultra",
        name: "Ultra",
        tier: "Premium",
        rpm: 600,
        rpd: 150_000,
        rpw: Some(900_000),
        duration: "30 Days",
        price_inr: "₹798",
        price_usd: "$15",
        platforms: "All Platforms",
        badge: "HIGH SPEED",
        highlight: "Built for multi-group bots & concurrent audio streams.",
    },
    PlanSpec {
        id: "max",
        name: "Max",
        tier: "Enterprise",
        rpm: 1_500,
        rpd: 500_000,
        rpw: Some(3_000_000),
        duration: "30 Days",
        price_inr: "₹1,699",
        price_usd: "$29",
        platforms: "All Platforms",
        badge: "BEAST",
        highlight: "Massive throughput with dedicated burst capacity.",
    },
    PlanSpec {
        id: "custom",
        name: "Custom",
        tier: "Dedicated",
        rpm: 0,
        rpd: 0,
        rpw: None,
        duration: "Flexible",
        price_inr: "Custom",
        price_usd: "Quote",
        platforms: "All + Custom",
        badge: "PRIVATE",
        highlight: "Tailored RPM/RPD, private routes & direct SLA support.",
    },
];

pub fn find_plan(id: &str) -> Option<&'static PlanSpec> {
    let key = id.trim().to_ascii_lowercase();
    PLANS.iter().find(|p| p.id == key)
}

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub bot_token: String,
    pub bot_name: String,
    pub bot_username: String,
    pub owner_id: i64,
    pub api_base_url: String,
    pub force_sub_channel: String,
    pub force_sub_url: String,
    pub support_url: String,
    pub docs_url: String,
    pub default_emoji_mode: EmojiMode,
    pub cf_account_id: Option<String>,
    pub cf_d1_database_id: Option<String>,
    pub cf_api_token: Option<String>,
    pub cf_auth_email: Option<String>,
    pub cf_auth_key: Option<String>,
    pub cf_ai_model: String,
    pub inception_api_key: Option<String>,
    pub inception_url: String,
    pub inception_model: String,
    pub port: u16,
}

impl AppConfig {
    pub fn from_env() -> Result<Self> {
        let bot_token = env::var("BOT_TOKEN")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| anyhow!("BOT_TOKEN is required"))?;

        let owner_id = opt_env("OWNER_ID", "0").parse::<i64>().unwrap_or(0);
        let force_sub_channel = opt_env("FORCE_SUB_CHANNEL", "");
        let force_sub_url = {
            let explicit = opt_env("FORCE_SUB_URL", "");
            if !explicit.is_empty() {
                explicit
            } else if let Some(u) = force_sub_channel.strip_prefix('@') {
                format!("https://t.me/{u}")
            } else {
                "https://t.me/YukiBots".to_string()
            }
        };

        Ok(Self {
            bot_token: bot_token.trim().to_string(),
            bot_name: opt_env("BOT_NAME", "Velox API"),
            bot_username: opt_env("BOT_USERNAME", "VeloxAPIBot")
                .trim_start_matches('@')
                .to_string(),
            owner_id,
            api_base_url: opt_env("VELOX_API_URL", "https://velox.yukiapi.site")
                .trim_end_matches('/')
                .to_string(),
            force_sub_channel,
            force_sub_url,
            support_url: opt_env("SUPPORT_URL", "https://t.me/YukiSupport"),
            docs_url: opt_env("DOCS_URL", "https://github.com/SUDEEPBOTS/velox-client"),
            default_emoji_mode: EmojiMode::parse(&opt_env("DEFAULT_EMOJI_MODE", "premium")),
            cf_account_id: opt_non_empty("CF_ACCOUNT_ID"),
            cf_d1_database_id: opt_non_empty("CF_D1_DATABASE_ID"),
            cf_api_token: opt_non_empty("CF_API_TOKEN"),
            cf_auth_email: opt_non_empty("CF_AUTH_EMAIL"),
            cf_auth_key: opt_non_empty("CF_AUTH_KEY"),
            cf_ai_model: opt_env("CF_AI_MODEL", "@cf/meta/llama-3.3-70b-instruct-fp8-fast"),
            inception_api_key: opt_non_empty("INCEPTION_API_KEY"),
            inception_url: opt_env(
                "INCEPTION_API_URL",
                "https://api.inceptionlabs.ai/v1/chat/completions",
            ),
            inception_model: opt_env("INCEPTION_MODEL", "mercury-3"),
            port: opt_env("PORT", "8080").parse::<u16>().unwrap_or(8080),
        })
    }

    pub fn d1_enabled(&self) -> bool {
        self.cf_account_id.is_some()
            && self.cf_d1_database_id.is_some()
            && (self.cf_api_token.is_some()
                || (self.cf_auth_email.is_some() && self.cf_auth_key.is_some()))
    }
}

fn opt_env(key: &str, default: &str) -> String {
    env::var(key)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| default.to_string())
}

fn opt_non_empty(key: &str) -> Option<String> {
    env::var(key)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plans_catalog_is_complete() {
        assert!(find_plan("free").is_some());
        assert!(find_plan("ULTRA").is_some());
        assert_eq!(find_plan("pro").unwrap().rpm, 150);
        assert_eq!(find_plan("max").unwrap().rpd, 500_000);
        assert!(find_plan("unknown").is_none());
    }

    #[test]
    fn emoji_mode_cycles_cleanly() {
        assert_eq!(EmojiMode::Auto.next(), EmojiMode::Premium);
        assert_eq!(EmojiMode::Premium.next(), EmojiMode::Standard);
        assert_eq!(EmojiMode::Standard.next(), EmojiMode::Auto);
        assert!(EmojiMode::Premium.should_use_premium(false));
        assert!(!EmojiMode::Standard.should_use_premium(true));
        assert!(EmojiMode::Auto.should_use_premium(true));
    }
}
