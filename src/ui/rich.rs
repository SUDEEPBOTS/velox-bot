//! Telegram Bot API 10.1 Rich Message UI builder for Velox API Bot.
//!
//! Renders native `<table>`, `<details>` accordions, `<input type="checkbox">` live checklists,
//! `<mark>` status badges, inline `<tg-button-row>` CTAs, `<pre><code>` copyable snippets,
//! and curated 3-pack Telegram Premium emojis — with clean fallback HTML for legacy clients.

use crate::bot_api::{BtnStyle, RichButton, RichCard};
use crate::config::{find_plan, AppConfig, EmojiMode, PlanSpec, PLANS};
use crate::d1::{AdminStats, ApiKeyRecord, BotUserRecord};
use crate::health::ApiHealth;
use crate::ui::emoji::{escape_html, format_num, format_uptime, progress_bar, EmojiCtx};

/// Home / `/start` Rich Card with live edge status, expandable Capabilities/Platforms/Edge panels,
/// and dynamic 2-step onboarding checklist that ticks & strikes items automatically.
pub fn build_start_card(
    ctx: EmojiCtx,
    cfg: &AppConfig,
    user: &BotUserRecord,
    health: &ApiHealth,
) -> RichCard {
    let status_badge = if health.online {
        format!("<mark>ONLINE · {}ms</mark>", health.latency_ms)
    } else {
        "<mark>DEGRADED</mark>".to_string()
    };

    let ch_item = if user.channel_joined {
        format!(
            "<li><input type=\"checkbox\" checked><s>Join Channel</s></li>"
        )
    } else {
        "<li><input type=\"checkbox\">Join Channel</li>".to_string()
    };
    let key_item = if user.has_key {
        "<li><input type=\"checkbox\" checked><s>Get API Key</s></li>".to_string()
    } else {
        "<li><input type=\"checkbox\">Get API Key</li>".to_string()
    };

    let rich_html = format!(
        "<h3>{bolt} {name}</h3>\
         <p>High-speed media search, resolution &amp; direct audio/video streaming API built for bots and backends. {status_badge}</p>\
         <details><summary>{sparkles} Capabilities</summary>\
         <ul>\
           <li><b>Instant Search</b> — Low-latency track &amp; playlist lookup</li>\
           <li><b>Direct Streams</b> — Audio/video URLs with HTTP <code>206</code> range support</li>\
           <li><b>Edge Cached</b> — Sub-50ms warm cache hits over HTTP/2</li>\
           <li><b>Rust SDK</b> — Official async <code>velox-client</code> crate</li>\
         </ul></details>\
         <details><summary>{bcast} Platforms &amp; SDKs</summary>\
         <table bordered striped compact>\
           <tr><th>Layer</th><th>Support</th></tr>\
           <tr><td>Media</td><td>YouTube · YouTube Music</td></tr>\
           <tr><td>Protocol</td><td>REST JSON · HTTP/2 Ranges</td></tr>\
           <tr><td>SDKs</td><td>Rust · Python · Node.js · Go</td></tr>\
           <tr><td>Endpoint</td><td><code>{api}</code></td></tr>\
         </table></details>\
         <details><summary>{ping} Live Edge Status</summary>\
         <table bordered compact>\
           <tr><td>Engine</td><td><code>{engine}</code></td></tr>\
           <tr><td>Uptime</td><td><code>{uptime}</code></td></tr>\
           <tr><td>Cache</td><td>{sc} search · {rc} resolve</td></tr>\
         </table></details>\
         <h4>{star} Get Started</h4>\
         <p>Complete two quick steps to unlock your free developer key:</p>\
         <ul>{ch_item}{key_item}</ul>\
         <footer>{shield} Store your key safely in <code>.env</code> · Never share it publicly.</footer>",
        bolt = ctx.icon("BOLT"),
        name = escape_html(&cfg.bot_name),
        sparkles = ctx.icon("SPARKLES"),
        bcast = ctx.icon("BROADCAST"),
        api = escape_html(&cfg.api_base_url),
        ping = ctx.icon("PING"),
        engine = if health.engine.is_empty() {
            "rust-edge"
        } else {
            &health.engine
        },
        uptime = format_uptime(health.uptime_sec),
        sc = format_num(health.search_cache_entries),
        rc = format_num(health.resolve_cache_entries),
        star = ctx.icon("STAR"),
        shield = ctx.icon("SHIELD"),
    );

    let fallback_html = format!(
        "{bolt} <b>{name}</b>\n\
         <blockquote>High-speed media search &amp; direct streaming API.\n\
         Status: <code>{st}</code> ({lat} ms)</blockquote>\n\n\
         <b>Get Started</b>\n\
         {c1} Join Channel\n\
         {c2} Get API Key",
        bolt = ctx.icon("BOLT"),
        name = escape_html(&cfg.bot_name),
        st = if health.online { "ONLINE" } else { "DEGRADED" },
        lat = health.latency_ms,
        c1 = if user.channel_joined { "✅" } else { "☐" },
        c2 = if user.has_key { "✅" } else { "☐" },
    );

    let mut buttons = Vec::new();
    if !user.channel_joined && !cfg.force_sub_channel.is_empty() {
        buttons.push(vec![RichButton::url(
            ctx,
            Some("MEGAPHONE"),
            "Join Channel",
            &cfg.force_sub_url,
            Some(BtnStyle::Primary),
        )]);
        buttons.push(vec![RichButton::cb(
            ctx,
            Some("KEY"),
            "Verify & Get API Key",
            "key:claim",
            Some(BtnStyle::Success),
        )]);
    } else if !user.has_key {
        buttons.push(vec![RichButton::cb(
            ctx,
            Some("KEY"),
            "Get API Key",
            "key:claim",
            Some(BtnStyle::Primary),
        )]);
    } else {
        buttons.push(vec![RichButton::cb(
            ctx,
            Some("KEY"),
            "View API Key",
            "panel:key",
            Some(BtnStyle::Primary),
        )]);
    }

    buttons.push(vec![
        RichButton::cb(ctx, Some("DIAMOND"), "Explore Plans", "panel:plans", None),
        RichButton::cb(ctx, Some("STATS"), "Current Plan", "panel:plan", None),
    ]);
    buttons.push(vec![
        RichButton::cb(ctx, Some("BOX"), "Quickstart Docs", "panel:docs", None),
        RichButton::cb(ctx, Some("PING"), "Edge Status", "panel:status", None),
    ]);

    RichCard {
        rich_html,
        fallback_html,
        buttons,
        premium_used: ctx.premium,
    }
}

/// API Key card — shows full raw key ONLY right after create/rotate with 1-tap `copy_text`.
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
        "<mark>None</mark>"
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
        .unwrap_or_else(|| "No key issued yet — tap Generate Key".to_string());

    let note = if fresh_raw_key.is_some() {
        "<p><b>Save this key now</b> — for security, the full secret is only shown once. Use <code>VELOX_API_KEY</code> in your <code>.env</code> file.</p>"
    } else if active {
        "<p>Only the masked prefix is stored for security. Tap <b>Rotate Key</b> anytime to mint a fresh secret (immediately invalidates the previous one).</p>"
    } else {
        "<p>Generate your free developer key to start calling <code>velox.yukiapi.site</code>.</p>"
    };

    let plan = find_plan(&user.plan).unwrap_or_else(|| find_plan("free").unwrap());
    let req_count = key_rec.map(|k| k.request_count).unwrap_or(0);
    let daily_lim = key_rec.map(|k| k.daily_limit).unwrap_or(plan.rpd);
    let rpm_lim = key_rec.map(|k| k.rpm_limit).unwrap_or(plan.rpm);

    let rich_html = format!(
        "<h3>{key} API Key</h3>\
         <pre><code>{secret}</code></pre>\
         <hr/>\
         <table bordered compact>\
           <tr><td>Status</td><td>{status_badge}</td></tr>\
           <tr><td>Plan</td><td><b>{plan_name}</b> · {rpm} req/min</td></tr>\
           <tr><td>Requests</td><td>{used} / {lim}</td></tr>\
         </table>\
         {note}\
         <footer>Use <code>/plan</code> to view your quota bar, rate limits &amp; upgrade controls.</footer>",
        key = ctx.icon("KEY"),
        secret = escape_html(&display_key),
        plan_name = plan.name,
        rpm = format_num(rpm_lim),
        used = format_num(req_count),
        lim = if daily_lim == 0 {
            "Unlimited".to_string()
        } else {
            format_num(daily_lim)
        },
    );

    let fallback_html = format!(
        "{key} <b>API Key</b>\n<code>{secret}</code>\n\n\
         Status: <b>{st}</b> | Plan: <b>{plan_name}</b>\n\
         Requests: <code>{used}</code> / <code>{lim}</code>",
        key = ctx.icon("KEY"),
        secret = escape_html(&display_key),
        st = if active { "Active" } else { "None" },
        plan_name = plan.name,
        used = format_num(req_count),
        lim = if daily_lim == 0 {
            "Unlimited".to_string()
        } else {
            format_num(daily_lim)
        },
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
            RichButton::cb(ctx, Some("REFRESH"), "Rotate Key", "key:rotate", None),
            RichButton::cb(ctx, Some("SETTINGS"), "Settings", "panel:settings", None),
        ]);
    } else if active {
        buttons.push(vec![
            RichButton::cb(
                ctx,
                Some("REFRESH"),
                "Rotate Key",
                "key:rotate",
                Some(BtnStyle::Primary),
            ),
            RichButton::cb(
                ctx,
                Some("TRASH"),
                "Revoke",
                "key:revoke:ask",
                Some(BtnStyle::Danger),
            ),
        ]);
        buttons.push(vec![
            RichButton::cb(ctx, Some("SETTINGS"), "Settings", "panel:settings", None),
            RichButton::cb(ctx, Some("STATS"), "View Plan", "panel:plan", None),
        ]);
    } else {
        buttons.push(vec![RichButton::cb(
            ctx,
            Some("PLUS"),
            "Generate API Key",
            "key:claim",
            Some(BtnStyle::Success),
        )]);
    }
    buttons.push(vec![
        RichButton::cb(ctx, Some("BACK"), "Back", "panel:start", None),
        RichButton::cb(ctx, Some("STATS"), "View Plan", "panel:plan", None),
    ]);

    RichCard {
        rich_html,
        fallback_html,
        buttons,
        premium_used: ctx.premium,
    }
}

/// Current Plan card with crisp bordered table and visual quota bar.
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
        _ => "<mark>Ready</mark>",
    };
    let bar = progress_bar(used, rpd, 10);
    let expires = user
        .expires_at
        .map(|ts| format!("<tg-time unix=\"{ts}\" format=\"d\">scheduled</tg-time>"))
        .unwrap_or_else(|| plan.duration.to_string());

    let rich_html = format!(
        "<h3>{diamond} Current Plan</h3>\
         <p>View your live usage, rate limits, allowed platforms, and subscription controls.</p>\
         <hr/>\
         <table bordered striped compact>\
           <tr><td>Plan</td><td><b>{name}</b></td></tr>\
           <tr><td>Tier</td><td>{tier}</td></tr>\
           <tr><td>Platforms</td><td>{platforms}</td></tr>\
           <tr><td>Rate Limit</td><td>{rpm} req / min</td></tr>\
           <tr><td>Quota Used</td><td>{used} / {rpd_s}</td></tr>\
           <tr><td>Meter</td><td><code>{bar}</code></td></tr>\
           <tr><td>Validity</td><td>{expires}</td></tr>\
           <tr><td>Status</td><td>{status}</td></tr>\
         </table>",
        diamond = ctx.icon("DIAMOND"),
        name = plan.name,
        tier = plan.tier,
        platforms = plan.platforms,
        rpm = format_num(rpm),
        used = format_num(used),
        rpd_s = if rpd == 0 {
            "Unlimited".to_string()
        } else {
            format_num(rpd)
        },
    );

    let fallback_html = format!(
        "{diamond} <b>Current Plan: {name}</b>\n\
         <blockquote>Tier: {tier}\n\
         Rate Limit: <code>{rpm} req/min</code>\n\
         Usage: <code>{used} / {rpd_s}</code>\n\
         <code>{bar}</code></blockquote>",
        diamond = ctx.icon("DIAMOND"),
        name = plan.name,
        tier = plan.tier,
        rpm = format_num(rpm),
        used = format_num(used),
        rpd_s = if rpd == 0 {
            "Unlimited".to_string()
        } else {
            format_num(rpd)
        },
    );

    let buttons = vec![
        vec![RichButton::cb(
            ctx,
            Some("FIRE"),
            "Explore Plans",
            "panel:plans",
            Some(BtnStyle::Primary),
        )],
        vec![
            RichButton::cb(ctx, Some("BACK"), "Back", "panel:start", None),
            RichButton::cb(ctx, Some("REFRESH"), "Refresh", "panel:plan", None),
        ],
    ];

    RichCard {
        rich_html,
        fallback_html,
        buttons,
        premium_used: ctx.premium,
    }
}

/// Plans Explorer card — collapsible `<details>` accordion per plan with inline colored
/// `<tg-button-row>` CTAs + complete Quota Comparison `<table>` at the bottom.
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
            "Custom Quote".to_string()
        } else {
            format!("{} / {}", p.price_inr, p.price_usd)
        };
        let buy_label = if p.id == "custom" {
            "Request Custom Quote".to_string()
        } else {
            format!("Buy {}", p.name)
        };
        let style = if p.id == "ultra" || p.id == "max" {
            "success"
        } else {
            "primary"
        };
        accordions.push_str(&format!(
            "<details{open_attr}><summary>{star} {name} · <mark>{badge}</mark> — <code>{price}</code></summary>\
             <p>{hl}</p>\
             <table bordered compact>\
               <tr><td>Duration</td><td>{dur}</td></tr>\
               <tr><td>Platforms</td><td>{plat}</td></tr>\
               <tr><td>Tier</td><td>{tier}</td></tr>\
               <tr><td>Daily Quota</td><td>{rpd_s}</td></tr>\
               <tr><td>Price</td><td><b>{price}</b></td></tr>\
             </table>\
             <tg-button-row align=\"center\">\
               <tg-button type=\"url\" style=\"{style}\" url=\"{sup}\">{buy_label}</tg-button>\
             </tg-button-row></details>",
            star = ctx.icon("STAR"),
            name = p.name,
            badge = p.badge,
            hl = escape_html(p.highlight),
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
            "<tr><td><b>{label}</b></td><td>{rpm_s}</td><td>{rpd_s}</td><td>{rpw_s}</td></tr>"
        ));
    }

    let rich_html = format!(
        "<h3>{diamond} Velox API Plans</h3>\
         <p>Tap any tier to expand specs and purchase instantly.</p>\
         {accordions}\
         <hr/>\
         <h4>{stats} Quota Comparison</h4>\
         <table bordered striped compact>\
           <tr><th>Plan</th><th>RPM</th><th>RPD</th><th>RPW</th></tr>\
           {rows}\
         </table>",
        diamond = ctx.icon("DIAMOND"),
        stats = ctx.icon("STATS"),
    );

    let fallback_html = format!(
        "{diamond} <b>Velox API Plans</b>\n\
         <blockquote>Free: 20 RPM / 750 RPD\n\
         Starter: 75 RPM / 10k RPD (₹149)\n\
         Pro: 150 RPM / 25k RPD (₹298)\n\
         Ultra: 600 RPM / 150k RPD (₹798)\n\
         Max: 1,500 RPM / 500k RPD (₹1,699)</blockquote>",
        diamond = ctx.icon("DIAMOND"),
    );

    let buttons = vec![
        vec![
            RichButton::cb(ctx, None, "Pro", "plans:open:pro", None),
            RichButton::cb(ctx, None, "Ultra", "plans:open:ultra", Some(BtnStyle::Primary)),
            RichButton::cb(ctx, None, "Max", "plans:open:max", None),
        ],
        vec![
            RichButton::cb(ctx, Some("BACK"), "Back", "panel:plan", None),
            RichButton::url(
                ctx,
                Some("CHAT"),
                "Contact Support",
                &cfg.support_url,
                Some(BtnStyle::Success),
            ),
        ],
    ];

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

/// Developer Quickstart card with syntax-highlighted snippets + 1-tap `copy_text`.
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
        "<h3>{box_i} Developer Quickstart</h3>\
         <p>Base URL: <code>{api}</code> · Always store <code>VELOX_API_KEY</code> in <code>.env</code>.</p>\
         <details open><summary>{bolt} cURL</summary>\
         <pre><code class=\"language-bash\">{curl_e}</code></pre></details>\
         <details><summary>{cpu} Rust (velox-client)</summary>\
         <pre><code class=\"language-rust\">{rust_e}</code></pre></details>\
         <details><summary>{sparkles} Python</summary>\
         <pre><code class=\"language-python\">{py_e}</code></pre></details>\
         <footer>Use <code>python-dotenv</code> or <code>dotenvy</code> — never hardcode secrets in source code.</footer>",
        box_i = ctx.icon("BOX"),
        api = escape_html(&cfg.api_base_url),
        bolt = ctx.icon("BOLT"),
        curl_e = escape_html(&curl),
        cpu = ctx.icon("CPU"),
        rust_e = escape_html(rust),
        sparkles = ctx.icon("SPARKLES"),
        py_e = escape_html(&py),
    );

    let fallback_html = format!(
        "{box_i} <b>Velox API Quickstart</b>\nBase URL: <code>{api}</code>\n<pre>{curl_e}</pre>",
        box_i = ctx.icon("BOX"),
        api = escape_html(&cfg.api_base_url),
        curl_e = escape_html(&curl),
    );

    let buttons = vec![
        vec![
            RichButton::copy(ctx, Some("BOLT"), "Copy cURL", curl, Some(BtnStyle::Primary)),
            RichButton::url(ctx, Some("BOX"), "Rust SDK", &cfg.docs_url, None),
        ],
        vec![
            RichButton::cb(ctx, Some("KEY"), "API Key", "panel:key", None),
            RichButton::cb(ctx, Some("BACK"), "Back", "panel:start", None),
        ],
    ];

    RichCard {
        rich_html,
        fallback_html,
        buttons,
        premium_used: ctx.premium,
    }
}

/// Live Edge Status card probing `velox.yukiapi.site/health`.
pub fn build_status_card(
    ctx: EmojiCtx,
    cfg: &AppConfig,
    health: &ApiHealth,
    d1_connected: bool,
) -> RichCard {
    let badge = if health.online {
        "<mark>OPERATIONAL</mark>"
    } else {
        "<mark>DEGRADED</mark>"
    };
    let rich_html = format!(
        "<h3>{ping} Velox Edge Status</h3>\
         <p>{badge} · Live probe from <code>{api}</code></p>\
         <table bordered striped compact>\
           <tr><td>Latency</td><td><code>{lat} ms</code></td></tr>\
           <tr><td>Engine</td><td><code>{eng}</code></td></tr>\
           <tr><td>Runtime</td><td><code>{rt}</code></td></tr>\
           <tr><td>Uptime</td><td><code>{up}</code></td></tr>\
           <tr><td>Cipher</td><td>{ciph}</td></tr>\
           <tr><td>Search Cache</td><td>{sc} entries</td></tr>\
           <tr><td>Resolve Cache</td><td>{rc} entries</td></tr>\
           <tr><td>Keys DB (D1)</td><td>{db}</td></tr>\
         </table>",
        ping = ctx.icon("PING"),
        api = escape_html(&cfg.api_base_url),
        lat = health.latency_ms,
        eng = if health.engine.is_empty() { "edge" } else { &health.engine },
        rt = if health.runtime.is_empty() { "http2" } else { &health.runtime },
        up = format_uptime(health.uptime_sec),
        ciph = if health.cipher_ready { "Ready" } else { "Standby" },
        sc = format_num(health.search_cache_entries),
        rc = format_num(health.resolve_cache_entries),
        db = if d1_connected { "Connected" } else { "In-Memory" },
    );
    let fallback_html = format!(
        "{ping} <b>Velox Edge Status</b>\nLatency: <code>{lat} ms</code>\nUptime: <code>{up}</code>",
        ping = ctx.icon("PING"),
        lat = health.latency_ms,
        up = format_uptime(health.uptime_sec),
    );
    let buttons = vec![vec![
        RichButton::cb(ctx, Some("REFRESH"), "Refresh", "panel:status", Some(BtnStyle::Success)),
        RichButton::cb(ctx, Some("BACK"), "Back", "panel:start", None),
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
        "<h3>{set} Preferences</h3>\
         <table bordered compact>\
           <tr><td>Emoji Display</td><td><b>{mode_lbl}</b></td></tr>\
           <tr><td>Key Storage</td><td>Hashed (SHA-256)</td></tr>\
           <tr><td>API Auth</td><td><code>Bearer vx_live_...</code></td></tr>\
         </table>\
         <footer>{shield} Premium custom emojis render automatically when supported by Telegram.</footer>",
        set = ctx.icon("SETTINGS"),
        mode_lbl = mode.label(),
        shield = ctx.icon("SHIELD"),
    );
    let fallback_html = format!(
        "{set} <b>Preferences</b>\nEmoji Display: <b>{mode_lbl}</b>",
        set = ctx.icon("SETTINGS"),
        mode_lbl = mode.label(),
    );
    let buttons = vec![
        vec![RichButton::cb(
            ctx,
            Some("SPARKLES"),
            format!("Emojis: {}", mode.as_str().to_uppercase()),
            "settings:emoji:cycle",
            Some(BtnStyle::Primary),
        )],
        vec![
            RichButton::cb(ctx, Some("KEY"), "API Key", "panel:key", None),
            RichButton::cb(ctx, Some("BACK"), "Back", "panel:start", None),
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
        "<h3>{warn} Revoke API Key?</h3>\
         <p>Key <code>{prefix}</code> will immediately stop working on all requests.</p>\
         <footer>You can generate a fresh key anytime from <code>/key</code>.</footer>",
        warn = ctx.icon("WARN"),
        prefix = escape_html(prefix),
    );
    let fallback_html = format!(
        "{warn} <b>Revoke API Key?</b>\n<code>{prefix}</code> will stop working immediately.",
        warn = ctx.icon("WARN"),
        prefix = escape_html(prefix),
    );
    let buttons = vec![vec![
        RichButton::cb(
            ctx,
            Some("TRASH"),
            "Confirm Revoke",
            "key:revoke:yes",
            Some(BtnStyle::Danger),
        ),
        RichButton::cb(ctx, Some("BACK"), "Cancel", "panel:key", None),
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
        "<mark>D1 LIVE</mark>"
    } else {
        "<mark>MEMORY</mark>"
    };
    let rich_html = format!(
        "<h3>{crown} Velox Admin Console</h3>\
         <p>Direct <code>KEYS_DB</code> telemetry · {db_badge}</p>\
         <table bordered striped compact>\
           <tr><td>Total Keys</td><td><b>{tot}</b></td></tr>\
           <tr><td>Active Keys</td><td><b>{act}</b></td></tr>\
           <tr><td>Revoked Keys</td><td>{rev}</td></tr>\
           <tr><td>Total Requests</td><td><b>{reqs}</b></td></tr>\
           <tr><td>Bot Users</td><td>{users}</td></tr>\
         </table>\
         <details><summary>{shield} Owner Commands</summary>\
         <ul>\
           <li><code>/genkey &lt;plan&gt; &lt;label&gt;</code> — Mint standalone key</li>\
           <li><code>/setplan &lt;user_id&gt; &lt;plan&gt; [days]</code> — Upgrade user</li>\
           <li><code>/revokekey &lt;prefix&gt;</code> — Revoke by prefix</li>\
           <li><code>/stats</code> — Live D1 &amp; edge summary</li>\
         </ul></details>",
        crown = ctx.icon("CROWN"),
        tot = format_num(st.total_keys),
        act = format_num(st.active_keys),
        rev = format_num(st.revoked_keys),
        reqs = format_num(st.total_requests),
        users = format_num(st.total_bot_users),
        shield = ctx.icon("SHIELD"),
    );
    let fallback_html = format!(
        "{crown} <b>Admin Console</b>\nKeys: {act}/{tot} | Reqs: {reqs} | Users: {users}",
        crown = ctx.icon("CROWN"),
        act = format_num(st.active_keys),
        tot = format_num(st.total_keys),
        reqs = format_num(st.total_requests),
        users = format_num(st.total_bot_users),
    );
    let buttons = vec![vec![
        RichButton::cb(ctx, Some("REFRESH"), "Refresh", "panel:admin", Some(BtnStyle::Success)),
        RichButton::cb(ctx, Some("BACK"), "Back", "panel:start", None),
    ]];
    RichCard {
        rich_html,
        fallback_html,
        buttons,
        premium_used: ctx.premium,
    }
}

pub fn build_help_card(ctx: EmojiCtx, is_owner: bool) -> RichCard {
    let admin_block = if is_owner {
        format!(
            "<details><summary>{crown} Owner Tools</summary>\
             <ul>\
               <li><code>/admin</code> — Live KEYS_DB console</li>\
               <li><code>/genkey &lt;plan&gt; &lt;label&gt;</code> — Mint API key</li>\
               <li><code>/setplan &lt;uid&gt; &lt;plan&gt; [days]</code> — Upgrade plan</li>\
               <li><code>/revokekey &lt;prefix&gt;</code> — Revoke key</li>\
             </ul></details>",
            crown = ctx.icon("CROWN"),
        )
    } else {
        String::new()
    };
    let rich_html = format!(
        "<h3>{info} Commands</h3>\
         <table bordered striped compact>\
           <tr><td><code>/start</code></td><td>Home &amp; onboarding checklist</td></tr>\
           <tr><td><code>/key</code></td><td>View, rotate or revoke API key</td></tr>\
           <tr><td><code>/plan</code></td><td>Current plan &amp; live quota bar</td></tr>\
           <tr><td><code>/plans</code></td><td>Compare tiers &amp; pricing</td></tr>\
           <tr><td><code>/docs</code></td><td>cURL, Rust &amp; Python quickstart</td></tr>\
           <tr><td><code>/status</code></td><td>Live Velox edge monitor</td></tr>\
           <tr><td><code>/settings</code></td><td>Emoji &amp; security preferences</td></tr>\
         </table>\
         {admin_block}",
        info = ctx.icon("INFO"),
    );
    let fallback_html = format!(
        "{info} <b>Commands</b>\n/start · /key · /plan · /plans · /docs · /status · /settings",
        info = ctx.icon("INFO"),
    );
    let buttons = vec![vec![
        RichButton::cb(ctx, Some("BACK"), "Back", "panel:start", Some(BtnStyle::Primary)),
    ]];
    RichCard {
        rich_html,
        fallback_html,
        buttons,
        premium_used: ctx.premium,
    }
}
