//! Telegram Bot API 10.1 Rich Message UI builder for Velox API Bot.
//!
//! Designed for calm, high-contrast-safe readability:
//! - Natural Telegram sans-serif hierarchy (minimal bolding, no ALL-CAPS shouting).
//! - Inline `<code>` reserved strictly for secrets, commands, and URLs.
//! - Subtle premium emoji accents only where they add clarity (hero / buttons / status).
//! - Native `<table>`, `<details>` accordions, `<input type="checkbox">` checklists,
//!   `<mark>` status pills, and inline `<tg-button-row>` CTAs.

use crate::bot_api::{BtnStyle, RichButton, RichCard};
use crate::config::{find_plan, AppConfig, EmojiMode, PlanSpec, PLANS};
use crate::d1::{AdminStats, ApiKeyRecord, BotUserRecord};
use crate::health::ApiHealth;
use crate::ui::emoji::{escape_html, format_num, format_uptime, progress_bar, EmojiCtx};

/// Home / `/start` Rich Card with calm layout, collapsible info panels,
/// and a dynamic 2-step onboarding checklist.
pub fn build_start_card(
    ctx: EmojiCtx,
    cfg: &AppConfig,
    user: &BotUserRecord,
    health: &ApiHealth,
    is_owner: bool,
) -> RichCard {
    let ch_item = if user.channel_joined {
        "<li><input type=\"checkbox\" checked><s>Join Channel</s></li>"
    } else {
        "<li><input type=\"checkbox\">Join Channel</li>"
    };
    let key_item = if user.has_key {
        "<li><input type=\"checkbox\" checked><s>Get API Key</s></li>"
    } else {
        "<li><input type=\"checkbox\">Get API Key</li>"
    };

    let state_label = if health.online {
        format!("Online ({} ms)", health.latency_ms)
    } else {
        "Degraded".to_string()
    };

    let rich_html = format!(
        "<h3>{bolt} {name}</h3>\
         <p>A fast media search and extraction API for direct audio, video streams, and metadata over REST.</p>\
         <details><summary>Capabilities</summary>\
         <ul>\
           <li>Instant track and playlist search</li>\
           <li>Direct audio and video streams with range support</li>\
           <li>Edge caching over HTTP/2 for low latency</li>\
           <li>Official async Rust SDK (velox-client)</li>\
         </ul></details>\
         <details><summary>Platforms</summary>\
         <table bordered compact>\
           <tr><td>Media</td><td>YouTube, YouTube Music</td></tr>\
           <tr><td>Protocol</td><td>REST JSON, HTTP/2</td></tr>\
           <tr><td>Status</td><td>{state_label}</td></tr>\
           <tr><td>Uptime</td><td>{uptime}</td></tr>\
         </table></details>\
         <h4>Get Started</h4>\
         <p>Get your free developer credentials in two steps:</p>\
         <ul>{ch_item}{key_item}</ul>",
        bolt = ctx.icon("BOLT"),
        name = escape_html(&cfg.bot_name),
        uptime = format_uptime(health.uptime_sec),
    );

    let fallback_html = format!(
        "{bolt} <b>{name}</b>\n\n\
         A fast media search and extraction API for direct audio, video streams, and metadata.\n\n\
         Get Started:\n\
         {c1} Join Channel\n\
         {c2} Get API Key",
        bolt = ctx.icon("BOLT"),
        name = escape_html(&cfg.bot_name),
        c1 = if user.channel_joined { "✓" } else { "☐" },
        c2 = if user.has_key { "✓" } else { "☐" },
    );

    let mut buttons = Vec::new();
    if !user.channel_joined && !cfg.force_sub_channel.is_empty() {
        buttons.push(vec![RichButton::url(
            ctx,
            None,
            "Join Channel",
            &cfg.force_sub_url,
            Some(BtnStyle::Primary),
        )]);
        buttons.push(vec![RichButton::cb(
            ctx,
            None,
            "Get API Key",
            "key:claim",
            None,
        )]);
    } else if !user.has_key {
        buttons.push(vec![RichButton::cb(
            ctx,
            None,
            "Get API Key",
            "key:claim",
            Some(BtnStyle::Primary),
        )]);
    } else {
        buttons.push(vec![RichButton::cb(
            ctx,
            None,
            "View API Key",
            "panel:key",
            Some(BtnStyle::Primary),
        )]);
    }

    buttons.push(vec![RichButton::cb(
        ctx,
        None,
        "Explore Plans",
        "panel:plans",
        None,
    )]);
    buttons.push(vec![
        RichButton::cb(ctx, None, "Quickstart", "panel:docs", None),
        RichButton::cb(ctx, None, "Status", "panel:status", None),
    ]);
    if is_owner {
        buttons.push(vec![RichButton::cb(
            ctx,
            Some("CROWN"),
            "Admin Panel",
            "panel:admin",
            Some(BtnStyle::Danger),
        )]);
    }

    RichCard {
        rich_html,
        fallback_html,
        buttons,
        premium_used: ctx.premium,
    }
}

/// API Key card — displays raw secret once right after create/rotate with 1-tap `copy_text`.
pub fn build_key_card(
    ctx: EmojiCtx,
    user: &BotUserRecord,
    key_rec: Option<&ApiKeyRecord>,
    fresh_raw_key: Option<&str>,
) -> RichCard {
    let active = key_rec.is_some_and(|k| k.status == "active");
    let status_badge = if active {
        "<mark>Active</mark>"
    } else if key_rec.is_some() {
        "<mark>Revoked</mark>"
    } else {
        "Not issued"
    };
    let display_key = fresh_raw_key
        .map(str::to_string)
        .or_else(|| key_rec.map(|k| k.key_prefix.clone()))
        .or_else(|| {
            if user.key_prefix.is_empty() {
                None
            } else {
                Some(user.key_prefix.clone())
            }
        })
        .unwrap_or_else(|| "No key issued yet".to_string());

    let footer = if fresh_raw_key.is_some() {
        "Save this secret now — it is shown only once. Store it in .env as VELOX_API_KEY."
    } else if active {
        "Use /plan to view your current plan, quotas, rate limits, and usage."
    } else {
        "Tap Generate Key below to issue your free developer credentials."
    };

    let rich_html = format!(
        "<h3>API Key</h3>\
         <pre><code>{secret}</code></pre>\
         <hr/>\
         <table bordered compact>\
           <tr><td>Status</td><td>{status_badge}</td></tr>\
         </table>\
         <footer>{footer}</footer>",
        secret = escape_html(&display_key),
    );

    let fallback_html = format!(
        "<b>API Key</b>\n<code>{secret}</code>\n\nStatus: {st}\n{footer}",
        secret = escape_html(&display_key),
        st = if active { "Active" } else { "Not issued" },
    );

    let mut buttons = Vec::new();
    if let Some(raw) = fresh_raw_key {
        buttons.push(vec![RichButton::copy(
            ctx,
            Some("KEY"),
            "Copy API Key",
            raw,
            Some(BtnStyle::Primary),
        )]);
        buttons.push(vec![
            RichButton::cb(ctx, None, "Rotate Key", "key:rotate", None),
            RichButton::cb(ctx, None, "Settings", "panel:settings", None),
        ]);
    } else if active {
        buttons.push(vec![
            RichButton::cb(
                ctx,
                None,
                "Rotate Key",
                "key:rotate",
                Some(BtnStyle::Primary),
            ),
            RichButton::cb(
                ctx,
                None,
                "Revoke",
                "key:revoke:ask",
                Some(BtnStyle::Danger),
            ),
        ]);
        buttons.push(vec![
            RichButton::cb(ctx, None, "Settings", "panel:settings", None),
            RichButton::cb(ctx, None, "View Plan", "panel:plan", None),
        ]);
    } else {
        buttons.push(vec![RichButton::cb(
            ctx,
            None,
            "Generate Key",
            "key:claim",
            Some(BtnStyle::Primary),
        )]);
    }
    buttons.push(vec![
        RichButton::cb(ctx, None, "Back", "panel:start", None),
        RichButton::cb(ctx, None, "View Plan", "panel:plan", None),
    ]);

    RichCard {
        rich_html,
        fallback_html,
        buttons,
        premium_used: ctx.premium,
    }
}

/// Current Plan card with clean key/value table and soft quota bar.
pub fn build_plan_card(
    ctx: EmojiCtx,
    user: &BotUserRecord,
    key_rec: Option<&ApiKeyRecord>,
) -> RichCard {
    let plan = find_plan(&user.plan).unwrap_or_else(|| find_plan("free").unwrap());
    let rpm = key_rec.map(|k| k.rpm_limit).unwrap_or(plan.rpm);
    let rpd = key_rec.map(|k| k.daily_limit).unwrap_or(plan.rpd);
    let used = key_rec.map(|k| k.request_count).unwrap_or(0);
    let status = match key_rec.map(|k| k.status.as_str()) {
        Some("active") => "<mark>Active</mark>",
        Some("revoked") => "<mark>Revoked</mark>",
        _ => "Ready",
    };
    let bar = progress_bar(used, rpd, 10);
    let rpd_s = if rpd == 0 {
        "Unlimited".to_string()
    } else {
        format_num(rpd)
    };
    let expires = user
        .expires_at
        .map(|ts| format!("<tg-time unix=\"{ts}\" format=\"d\">scheduled</tg-time>"))
        .unwrap_or_else(|| plan.duration.to_string());

    let rich_html = format!(
        "<h3>Current Plan</h3>\
         <p>View your live usage, rate limits, allowed platforms, and subscription controls.</p>\
         <hr/>\
         <table bordered compact>\
           <tr><td>Plan</td><td>{name}</td></tr>\
           <tr><td>Tier</td><td>{tier}</td></tr>\
           <tr><td>Platforms</td><td>{platforms}</td></tr>\
           <tr><td>Rate Limit</td><td>{rpm} req / min</td></tr>\
           <tr><td>Daily Usage</td><td>{used} / {rpd_s}</td></tr>\
           <tr><td>Meter</td><td>{bar}</td></tr>\
           <tr><td>Validity</td><td>{expires}</td></tr>\
           <tr><td>Status</td><td>{status}</td></tr>\
         </table>",
        name = plan.name,
        tier = plan.tier,
        platforms = plan.platforms,
        rpm = format_num(rpm),
        used = format_num(used),
    );

    let fallback_html = format!(
        "<b>Current Plan</b>\n\n\
         Plan: {name} ({tier})\n\
         Rate Limit: {rpm} req / min\n\
         Daily Usage: {used} / {rpd_s}",
        name = plan.name,
        tier = plan.tier,
        rpm = format_num(rpm),
        used = format_num(used),
    );

    let buttons = vec![
        vec![RichButton::cb(
            ctx,
            None,
            "Explore Plans",
            "panel:plans",
            Some(BtnStyle::Primary),
        )],
        vec![
            RichButton::cb(ctx, None, "Back", "panel:start", None),
            RichButton::cb(ctx, None, "Refresh", "panel:plan", None),
        ],
    ];

    RichCard {
        rich_html,
        fallback_html,
        buttons,
        premium_used: ctx.premium,
    }
}

/// Plans Explorer — calm collapsible accordions with inline purchase buttons + comparison matrix.
pub fn build_plans_card(
    ctx: EmojiCtx,
    cfg: &AppConfig,
    current_plan_id: &str,
    expanded: &str,
) -> RichCard {
    let mut accordions = String::new();
    for p in PLANS.iter().filter(|p| p.id != "free") {
        let open_attr = if p.id == expanded { " open" } else { "" };
        let rpd_s = if p.rpd == 0 {
            "Custom".to_string()
        } else {
            format_num(p.rpd)
        };
        let price = if p.id == "custom" {
            "Custom".to_string()
        } else {
            format!("{} / {}", p.price_inr, p.price_usd)
        };
        let buy_label = if p.id == "custom" {
            "Contact Support".to_string()
        } else {
            format!("Buy {}", p.name)
        };
        accordions.push_str(&format!(
            "<details{open_attr}><summary>{name}</summary>\
             <table bordered compact>\
               <tr><td>Duration</td><td>{dur}</td></tr>\
               <tr><td>Platforms</td><td>{plat}</td></tr>\
               <tr><td>Tier</td><td>{tier}</td></tr>\
               <tr><td>Daily Quota</td><td>{rpd_s}</td></tr>\
               <tr><td>Price</td><td>{price}</td></tr>\
             </table>\
             <tg-button-row align=\"center\">\
               <tg-button type=\"url\" style=\"primary\" url=\"{sup}\">{buy_label}</tg-button>\
             </tg-button-row></details>",
            name = p.name,
            dur = p.duration,
            plat = p.platforms,
            tier = p.tier,
            sup = escape_html(&cfg.support_url),
        ));
    }

    let mut rows = String::new();
    for p in PLANS {
        let label = format_plan_row_label(p, current_plan_id);
        let rpm_s = if p.rpm == 0 {
            "Custom".to_string()
        } else {
            format_num(p.rpm)
        };
        let rpd_s = if p.rpd == 0 {
            "Custom".to_string()
        } else {
            format_num(p.rpd)
        };
        let rpw_s = match p.rpw {
            Some(v) => format_num(v),
            None if p.id == "custom" => "Custom".to_string(),
            None => "—".to_string(),
        };
        rows.push_str(&format!(
            "<tr><td>{label}</td><td>{rpm_s}</td><td>{rpd_s}</td><td>{rpw_s}</td></tr>"
        ));
    }

    let rich_html = format!(
        "{accordions}\
         <h4>Quota Comparison</h4>\
         <table bordered compact>\
           <tr><th>Plan</th><th>RPM</th><th>RPD</th><th>RPW</th></tr>\
           {rows}\
         </table>"
    );

    let fallback_html = "<b>Velox API Plans</b>\n\n\
         Free: 20 RPM / 750 RPD\n\
         Starter: 75 RPM / 10,000 RPD (₹149)\n\
         Pro: 150 RPM / 25,000 RPD (₹298)\n\
         Ultra: 600 RPM / 150,000 RPD (₹798)\n\
         Max: 1,500 RPM / 500,000 RPD (₹1,699)"
        .to_string();

    let buttons = vec![vec![
        RichButton::cb(ctx, None, "Back", "panel:plan", None),
        RichButton::url(ctx, None, "Contact Support", &cfg.support_url, None),
    ]];

    RichCard {
        rich_html,
        fallback_html,
        buttons,
        premium_used: ctx.premium,
    }
}

fn format_plan_row_label(p: &PlanSpec, current_id: &str) -> String {
    if p.id.eq_ignore_ascii_case(current_id) {
        format!("{} (Current)", p.name)
    } else {
        p.name.to_string()
    }
}

/// Clean Quickstart card with collapsible code blocks and 1-tap `copy_text`.
pub fn build_docs_card(ctx: EmojiCtx, cfg: &AppConfig) -> RichCard {
    let curl = format!(
        "curl -H \"Authorization: Bearer $VELOX_API_KEY\" \\\n  \"{}/api/search?q=espresso\"",
        cfg.api_base_url
    );
    let rust = "use velox_client::{DownloadOptions, VeloxClient};\n\
                let client = VeloxClient::new(std::env::var(\"VELOX_API_KEY\")?)?;\n\
                let track = client.resolve(\"espresso\").await?;\n\
                client.download_audio(&track.id, \"track.webm\", DownloadOptions::default()).await?;";
    let py = format!(
        "import os, requests\n\
         r = requests.get(\"{}/api/me\", headers={{\"Authorization\": f\"Bearer {{os.environ['VELOX_API_KEY']}}\"}})\n\
         print(r.json())",
        cfg.api_base_url
    );

    let rich_html = format!(
        "<h3>Quickstart</h3>\
         <p>Base URL: <code>{api}</code></p>\
         <details open><summary>cURL</summary>\
         <pre><code class=\"language-bash\">{curl_e}</code></pre></details>\
         <details><summary>Rust (velox-client)</summary>\
         <pre><code class=\"language-rust\">{rust_e}</code></pre></details>\
         <details><summary>Python</summary>\
         <pre><code class=\"language-python\">{py_e}</code></pre></details>\
         <footer>Store VELOX_API_KEY in .env using python-dotenv or dotenvy.</footer>",
        api = escape_html(&cfg.api_base_url),
        curl_e = escape_html(&curl),
        rust_e = escape_html(rust),
        py_e = escape_html(&py),
    );

    let fallback_html = format!(
        "<b>Quickstart</b>\nBase URL: <code>{api}</code>\n<pre>{curl_e}</pre>",
        api = escape_html(&cfg.api_base_url),
        curl_e = escape_html(&curl),
    );

    let buttons = vec![
        vec![
            RichButton::copy(ctx, None, "Copy cURL", curl, Some(BtnStyle::Primary)),
            RichButton::url(ctx, None, "Rust SDK", &cfg.docs_url, None),
        ],
        vec![
            RichButton::cb(ctx, None, "API Key", "panel:key", None),
            RichButton::cb(ctx, None, "Back", "panel:start", None),
        ],
    ];

    RichCard {
        rich_html,
        fallback_html,
        buttons,
        premium_used: ctx.premium,
    }
}

/// Clean Edge Status card probing `velox.yukiapi.site/health`.
pub fn build_status_card(
    ctx: EmojiCtx,
    cfg: &AppConfig,
    health: &ApiHealth,
    d1_connected: bool,
) -> RichCard {
    let badge = if health.online {
        "<mark>Online</mark>"
    } else {
        "<mark>Degraded</mark>"
    };
    let rich_html = format!(
        "<h3>Edge Status</h3>\
         <p>{badge} · {api}</p>\
         <table bordered compact>\
           <tr><td>Latency</td><td>{lat} ms</td></tr>\
           <tr><td>Engine</td><td>{eng}</td></tr>\
           <tr><td>Runtime</td><td>{rt}</td></tr>\
           <tr><td>Uptime</td><td>{up}</td></tr>\
           <tr><td>Cipher</td><td>{ciph}</td></tr>\
           <tr><td>Search Cache</td><td>{sc} entries</td></tr>\
           <tr><td>Resolve Cache</td><td>{rc} entries</td></tr>\
           <tr><td>Keys DB</td><td>{db}</td></tr>\
         </table>",
        api = escape_html(&cfg.api_base_url),
        lat = health.latency_ms,
        eng = if health.engine.is_empty() {
            "edge"
        } else {
            &health.engine
        },
        rt = if health.runtime.is_empty() {
            "http2"
        } else {
            &health.runtime
        },
        up = format_uptime(health.uptime_sec),
        ciph = if health.cipher_ready {
            "Ready"
        } else {
            "Standby"
        },
        sc = format_num(health.search_cache_entries),
        rc = format_num(health.resolve_cache_entries),
        db = if d1_connected { "Connected" } else { "In-Memory" },
    );
    let fallback_html = format!(
        "<b>Edge Status</b>\nLatency: {} ms\nUptime: {}",
        health.latency_ms,
        format_uptime(health.uptime_sec),
    );
    let buttons = vec![vec![
        RichButton::cb(ctx, None, "Refresh", "panel:status", Some(BtnStyle::Primary)),
        RichButton::cb(ctx, None, "Back", "panel:start", None),
    ]];
    RichCard {
        rich_html,
        fallback_html,
        buttons,
        premium_used: ctx.premium,
    }
}

pub fn build_settings_card(ctx: EmojiCtx, mode: EmojiMode) -> RichCard {
    let rich_html = format!(
        "<h3>Settings</h3>\
         <table bordered compact>\
           <tr><td>Emoji Display</td><td>{mode_lbl}</td></tr>\
           <tr><td>Key Storage</td><td>SHA-256 Hash</td></tr>\
           <tr><td>Auth Header</td><td>Bearer vx_live_...</td></tr>\
         </table>",
        mode_lbl = mode.label(),
    );
    let fallback_html = format!("<b>Settings</b>\nEmoji Display: {}", mode.label());
    let buttons = vec![
        vec![RichButton::cb(
            ctx,
            None,
            format!("Emojis: {}", mode.label()),
            "settings:emoji:cycle",
            Some(BtnStyle::Primary),
        )],
        vec![
            RichButton::cb(ctx, None, "API Key", "panel:key", None),
            RichButton::cb(ctx, None, "Back", "panel:start", None),
        ],
    ];
    RichCard {
        rich_html,
        fallback_html,
        buttons,
        premium_used: ctx.premium,
    }
}

pub fn build_revoke_confirm_card(ctx: EmojiCtx, prefix: &str) -> RichCard {
    let rich_html = format!(
        "<h3>Revoke API Key</h3>\
         <p>Key <code>{prefix}</code> will immediately stop working on all requests.</p>\
         <footer>You can issue a fresh key anytime from /key.</footer>",
        prefix = escape_html(prefix),
    );
    let fallback_html = format!(
        "<b>Revoke API Key?</b>\n<code>{}</code> will stop working immediately.",
        escape_html(prefix)
    );
    let buttons = vec![vec![
        RichButton::cb(
            ctx,
            None,
            "Confirm Revoke",
            "key:revoke:yes",
            Some(BtnStyle::Danger),
        ),
        RichButton::cb(ctx, None, "Cancel", "panel:key", None),
    ]];
    RichCard {
        rich_html,
        fallback_html,
        buttons,
        premium_used: ctx.premium,
    }
}

pub fn build_admin_card(ctx: EmojiCtx, st: &AdminStats) -> RichCard {
    let db_badge = if st.d1_connected {
        "<mark>D1 Live</mark>"
    } else {
        "In-Memory"
    };
    let recent_block = if st.recent_keys.is_empty() {
        "<p>No API keys found.</p>".to_string()
    } else {
        let mut rows = String::new();
        for k in &st.recent_keys {
            rows.push_str(&format!(
                "<tr><td><code>{}</code></td><td>{}</td><td>{}</td><td>{}</td></tr>",
                escape_html(&k.key_prefix),
                escape_html(&k.tier),
                format_num(k.request_count),
                escape_html(&k.status),
            ));
        }
        format!(
            "<details open><summary>Recent Keys ({cnt})</summary>\
             <table bordered compact>\
               <tr><th>Prefix</th><th>Tier</th><th>Reqs</th><th>Status</th></tr>\
               {rows}\
             </table></details>",
            cnt = st.recent_keys.len(),
        )
    };
    let rich_html = format!(
        "<h3>{crown} Admin Panel</h3>\
         <p>Database: {db_badge}</p>\
         <table bordered compact>\
           <tr><td>Total Keys</td><td>{tot}</td></tr>\
           <tr><td>Active Keys</td><td>{act}</td></tr>\
           <tr><td>Revoked Keys</td><td>{rev}</td></tr>\
           <tr><td>Total Requests</td><td>{reqs}</td></tr>\
           <tr><td>Bot Users</td><td>{users}</td></tr>\
         </table>\
         {recent_block}\
         <details><summary>Owner Commands</summary>\
         <ul>\
           <li><code>/genkey plan label</code> — Create standalone key</li>\
           <li><code>/setplan user_id plan days</code> — Upgrade user</li>\
           <li><code>/revokekey prefix</code> — Revoke by prefix</li>\
         </ul></details>",
        crown = ctx.icon("CROWN"),
        tot = format_num(st.total_keys),
        act = format_num(st.active_keys),
        rev = format_num(st.revoked_keys),
        reqs = format_num(st.total_requests),
        users = format_num(st.total_bot_users),
    );
    let fallback_html = format!(
        "<b>Admin Panel</b>\nKeys: {act}/{tot} | Reqs: {reqs} | Users: {users}",
        act = format_num(st.active_keys),
        tot = format_num(st.total_keys),
        reqs = format_num(st.total_requests),
        users = format_num(st.total_bot_users),
    );
    let buttons = vec![
        vec![
            RichButton::cb(
                ctx,
                None,
                "Mint Pro Key",
                "admin:mint:pro",
                Some(BtnStyle::Primary),
            ),
            RichButton::cb(ctx, None, "Refresh", "panel:admin", None),
        ],
        vec![
            RichButton::cb(ctx, None, "Edge Status", "panel:status", None),
            RichButton::cb(ctx, None, "Back", "panel:start", None),
        ],
    ];
    RichCard {
        rich_html,
        fallback_html,
        buttons,
        premium_used: ctx.premium,
    }
}

pub fn build_help_card(ctx: EmojiCtx, is_owner: bool) -> RichCard {
    let admin_block = if is_owner {
        "<details><summary>Owner Tools</summary>\
         <ul>\
           <li><code>/admin</code> — Admin panel</li>\
           <li><code>/genkey plan label</code> — Mint API key</li>\
           <li><code>/setplan uid plan days</code> — Upgrade plan</li>\
           <li><code>/revokekey prefix</code> — Revoke key</li>\
         </ul></details>"
    } else {
        ""
    };
    let rich_html = format!(
        "<h3>Commands</h3>\
         <table bordered compact>\
           <tr><td><code>/start</code></td><td>Home &amp; onboarding</td></tr>\
           <tr><td><code>/key</code></td><td>Manage API key</td></tr>\
           <tr><td><code>/plan</code></td><td>Current plan &amp; usage</td></tr>\
           <tr><td><code>/plans</code></td><td>Plans &amp; pricing</td></tr>\
           <tr><td><code>/docs</code></td><td>Quickstart examples</td></tr>\
           <tr><td><code>/status</code></td><td>Live edge status</td></tr>\
           <tr><td><code>/settings</code></td><td>Preferences</td></tr>\
         </table>\
         {admin_block}"
    );
    let fallback_html =
        "<b>Commands</b>\n/start · /key · /plan · /plans · /docs · /status · /settings".to_string();
    let buttons = vec![vec![RichButton::cb(
        ctx,
        None,
        "Back",
        "panel:start",
        Some(BtnStyle::Primary),
    )]];
    RichCard {
        rich_html,
        fallback_html,
        buttons,
        premium_used: ctx.premium,
    }
}
