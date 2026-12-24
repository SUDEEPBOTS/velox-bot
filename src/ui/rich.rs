//! Telegram Bot API 10.1 Rich Message UI builder for Velox API Bot.
//!
//! Combines calm, readable typography (minimal bold, sentence case, reserved `<code>`)
//! with curated 3-pack Telegram Premium Emojis across headings, accordions, labels,
//! in-card `<tg-button>` elements, and every inline keyboard button.

use crate::bot_api::{BtnStyle, RichButton, RichCard};
use crate::config::{find_plan, AppConfig, EmojiMode, PlanSpec, PLANS};
use crate::d1::{AdminStats, ApiKeyRecord, BotUserRecord};
use crate::health::ApiHealth;
use crate::ui::emoji::{escape_html, format_num, format_uptime, progress_bar, EmojiCtx};

/// Home / `/start` Rich Card with calm layout, collapsible info panels,
/// premium emoji accents, and a dynamic 2-step onboarding checklist.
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
         <details><summary>{sparkles} Capabilities</summary>\
         <ul>\
           <li>Instant track and playlist search</li>\
           <li>Direct audio and video streams with range support</li>\
           <li>Edge caching over HTTP/2 for low latency</li>\
           <li>Official async Rust SDK (velox-client)</li>\
         </ul></details>\
         <details><summary>{bcast} Platforms</summary>\
         <table bordered compact>\
           <tr><td>{music} Media</td><td>YouTube, YouTube Music</td></tr>\
           <tr><td>{globe} Protocol</td><td>REST JSON, HTTP/2</td></tr>\
           <tr><td>{ping} Status</td><td>{state_label}</td></tr>\
           <tr><td>{timer} Uptime</td><td>{uptime}</td></tr>\
         </table></details>\
         <h4>{star} Get Started</h4>\
         <p>Get your free developer credentials in two steps:</p>\
         <ul>{ch_item}{key_item}</ul>",
        bolt = ctx.icon("BOLT"),
        name = escape_html(&cfg.bot_name),
        sparkles = ctx.icon("SPARKLES"),
        bcast = ctx.icon("BROADCAST"),
        music = ctx.icon("MUSIC"),
        globe = ctx.icon("PING"),
        ping = ctx.icon("CHECK"),
        timer = ctx.icon("TIMER"),
        star = ctx.icon("STAR"),
        uptime = format_uptime(health.uptime_sec),
    );

    let fallback_html = format!(
        "{bolt} <b>{name}</b>\n\n\
         A fast media search and extraction API for direct audio, video streams, and metadata.\n\n\
         {star} Get Started:\n\
         {c1} Join Channel\n\
         {c2} Get API Key",
        bolt = ctx.icon("BOLT"),
        name = escape_html(&cfg.bot_name),
        star = ctx.icon("STAR"),
        c1 = if user.channel_joined { "✓" } else { "☐" },
        c2 = if user.has_key { "✓" } else { "☐" },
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
            "Get API Key",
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

    buttons.push(vec![RichButton::cb(
        ctx,
        Some("DIAMOND"),
        "Explore Plans",
        "panel:plans",
        None,
    )]);
    buttons.push(vec![
        RichButton::cb(ctx, Some("BOX"), "Quickstart", "panel:docs", None),
        RichButton::cb(ctx, Some("PING"), "Status", "panel:status", None),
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
        format!("<mark>{} Active</mark>", ctx.icon("VERIFIED"))
    } else if key_rec.is_some() {
        format!("<mark>{} Revoked</mark>", ctx.icon("WARN"))
    } else {
        "Not issued".to_string()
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
        format!(
            "{} Save this secret now — shown only once. Store it in .env as VELOX_API_KEY.",
            ctx.icon("SHIELD")
        )
    } else if active {
        format!(
            "{} Use /plan to view your current plan, quotas, rate limits, and usage.",
            ctx.icon("INFO")
        )
    } else {
        format!(
            "{} Tap Generate Key below to issue your free developer credentials.",
            ctx.icon("SPARKLES")
        )
    };

    let rich_html = format!(
        "<h3>{key} API Key</h3>\
         <pre><code>{secret}</code></pre>\
         <hr/>\
         <table bordered compact>\
           <tr><td>{shield} Status</td><td>{status_badge}</td></tr>\
         </table>\
         <footer>{footer}</footer>",
        key = ctx.icon("KEY"),
        shield = ctx.icon("SHIELD"),
        secret = escape_html(&display_key),
    );

    let fallback_html = format!(
        "{key} <b>API Key</b>\n<code>{secret}</code>\n\nStatus: {st}\n{footer}",
        key = ctx.icon("KEY"),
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
            "Generate Key",
            "key:claim",
            Some(BtnStyle::Primary),
        )]);
    }
    buttons.push(vec![
        RichButton::cb(ctx, Some("BACK"), "Back", "panel:start", None),
        RichButton::cb(ctx, Some("DIAMOND"), "View Plan", "panel:plan", None),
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
        Some("active") => format!("<mark>{} Active</mark>", ctx.icon("VERIFIED")),
        Some("revoked") => format!("<mark>{} Revoked</mark>", ctx.icon("WARN")),
        _ => "Ready".to_string(),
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
        "<h3>{diamond} Current Plan</h3>\
         <p>View your live usage, rate limits, allowed platforms, and subscription controls.</p>\
         <hr/>\
         <table bordered compact>\
           <tr><td>{star} Plan</td><td>{name}</td></tr>\
           <tr><td>{crown} Tier</td><td>{tier}</td></tr>\
           <tr><td>{bcast} Platforms</td><td>{platforms}</td></tr>\
           <tr><td>{bolt} Rate Limit</td><td>{rpm} req / min</td></tr>\
           <tr><td>{stats} Daily Usage</td><td>{used} / {rpd_s}</td></tr>\
           <tr><td>{eq} Meter</td><td>{bar}</td></tr>\
           <tr><td>{timer} Validity</td><td>{expires}</td></tr>\
           <tr><td>{shield} Status</td><td>{status}</td></tr>\
         </table>",
        diamond = ctx.icon("DIAMOND"),
        star = ctx.icon("STAR"),
        crown = ctx.icon("CROWN"),
        bcast = ctx.icon("BROADCAST"),
        bolt = ctx.icon("BOLT"),
        stats = ctx.icon("STATS"),
        eq = ctx.icon("EQUALIZER"),
        timer = ctx.icon("TIMER"),
        shield = ctx.icon("SHIELD"),
        name = plan.name,
        tier = plan.tier,
        platforms = plan.platforms,
        rpm = format_num(rpm),
        used = format_num(used),
    );

    let fallback_html = format!(
        "{diamond} <b>Current Plan</b>\n\n\
         Plan: {name} ({tier})\n\
         Rate Limit: {rpm} req / min\n\
         Daily Usage: {used} / {rpd_s}",
        diamond = ctx.icon("DIAMOND"),
        name = plan.name,
        tier = plan.tier,
        rpm = format_num(rpm),
        used = format_num(used),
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

/// Plans Explorer — collapsible accordions with premium emoji titles,
/// inline purchase buttons, and a clean comparison matrix.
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
        let icon_key = match p.id {
            "starter" => "SPARKLES",
            "pro" => "STAR",
            "ultra" => "BOLT",
            "max" => "FIRE",
            _ => "DIAMOND",
        };
        accordions.push_str(&format!(
            "<details{open_attr}><summary>{ic} {name}</summary>\
             <table bordered compact>\
               <tr><td>Duration</td><td>{dur}</td></tr>\
               <tr><td>Platforms</td><td>{plat}</td></tr>\
               <tr><td>Tier</td><td>{tier}</td></tr>\
               <tr><td>Daily Quota</td><td>{rpd_s}</td></tr>\
               <tr><td>Price</td><td>{price}</td></tr>\
             </table>\
             <tg-button-row align=\"center\">\
               <tg-button type=\"url\" style=\"primary\" url=\"{sup}\">{ic} {buy_label}</tg-button>\
             </tg-button-row></details>",
            ic = ctx.icon(icon_key),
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
        "<h3>{diamond} Velox Plans</h3>\
         {accordions}\
         <h4>{stats} Quota Comparison</h4>\
         <table bordered compact>\
           <tr><th>Plan</th><th>RPM</th><th>RPD</th><th>RPW</th></tr>\
           {rows}\
         </table>",
        diamond = ctx.icon("DIAMOND"),
        stats = ctx.icon("STATS"),
    );

    let fallback_html = format!(
        "{diamond} <b>Velox API Plans</b>\n\n\
         Free: 20 RPM / 750 RPD\n\
         Starter: 75 RPM / 10,000 RPD (₹149)\n\
         Pro: 150 RPM / 25,000 RPD (₹298)\n\
         Ultra: 600 RPM / 150,000 RPD (₹798)\n\
         Max: 1,500 RPM / 500,000 RPD (₹1,699)",
        diamond = ctx.icon("DIAMOND"),
    );

    let buttons = vec![vec![
        RichButton::cb(ctx, Some("BACK"), "Back", "panel:plan", None),
        RichButton::url(ctx, Some("CHAT"), "Contact Support", &cfg.support_url, Some(BtnStyle::Success)),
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
        "<h3>{box_i} Quickstart</h3>\
         <p>Base URL: <code>{api}</code></p>\
         <details open><summary>{bolt} cURL</summary>\
         <pre><code class=\"language-bash\">{curl_e}</code></pre></details>\
         <details><summary>{cpu} Rust (velox-client)</summary>\
         <pre><code class=\"language-rust\">{rust_e}</code></pre></details>\
         <details><summary>{sparkles} Python</summary>\
         <pre><code class=\"language-python\">{py_e}</code></pre></details>\
         <footer>{shield} Store VELOX_API_KEY in .env using python-dotenv or dotenvy.</footer>",
        box_i = ctx.icon("BOX"),
        bolt = ctx.icon("BOLT"),
        cpu = ctx.icon("CPU"),
        sparkles = ctx.icon("SPARKLES"),
        shield = ctx.icon("SHIELD"),
        api = escape_html(&cfg.api_base_url),
        curl_e = escape_html(&curl),
        rust_e = escape_html(rust),
        py_e = escape_html(&py),
    );

    let fallback_html = format!(
        "{box_i} <b>Quickstart</b>\nBase URL: <code>{api}</code>\n<pre>{curl_e}</pre>",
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

/// Clean Edge Status card probing `velox.yukiapi.site/health`.
pub fn build_status_card(
    ctx: EmojiCtx,
    cfg: &AppConfig,
    health: &ApiHealth,
    d1_connected: bool,
) -> RichCard {
    let badge = if health.online {
        format!("<mark>{} Online</mark>", ctx.icon("VERIFIED"))
    } else {
        format!("<mark>{} Degraded</mark>", ctx.icon("WARN"))
    };
    let rich_html = format!(
        "<h3>{ping} Edge Status</h3>\
         <p>{badge} · {api}</p>\
         <table bordered compact>\
           <tr><td>{bolt} Latency</td><td>{lat} ms</td></tr>\
           <tr><td>{cpu} Engine</td><td>{eng}</td></tr>\
           <tr><td>{gear} Runtime</td><td>{rt}</td></tr>\
           <tr><td>{timer} Uptime</td><td>{up}</td></tr>\
           <tr><td>{lock} Cipher</td><td>{ciph}</td></tr>\
           <tr><td>{search} Search Cache</td><td>{sc} entries</td></tr>\
           <tr><td>{bcast} Resolve Cache</td><td>{rc} entries</td></tr>\
           <tr><td>{db_i} Keys DB</td><td>{db}</td></tr>\
         </table>",
        ping = ctx.icon("PING"),
        bolt = ctx.icon("BOLT"),
        cpu = ctx.icon("CPU"),
        gear = ctx.icon("GEAR"),
        timer = ctx.icon("TIMER"),
        lock = ctx.icon("LOCK"),
        search = ctx.icon("SEARCH"),
        bcast = ctx.icon("BROADCAST"),
        db_i = ctx.icon("DB"),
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
        "{ping} <b>Edge Status</b>\nLatency: {} ms\nUptime: {}",
        health.latency_ms,
        format_uptime(health.uptime_sec),
        ping = ctx.icon("PING"),
    );
    let buttons = vec![vec![
        RichButton::cb(ctx, Some("REFRESH"), "Refresh", "panel:status", Some(BtnStyle::Primary)),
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
        "<h3>{set} Settings</h3>\
         <table bordered compact>\
           <tr><td>{sparkles} Emoji Display</td><td>{mode_lbl}</td></tr>\
           <tr><td>{lock} Key Storage</td><td>SHA-256 Hash</td></tr>\
           <tr><td>{key} Auth Header</td><td>Bearer vx_live_...</td></tr>\
         </table>",
        set = ctx.icon("SETTINGS"),
        sparkles = ctx.icon("SPARKLES"),
        lock = ctx.icon("LOCK"),
        key = ctx.icon("KEY"),
        mode_lbl = mode.label(),
    );
    let fallback_html = format!(
        "{set} <b>Settings</b>\nEmoji Display: {mode_lbl}",
        set = ctx.icon("SETTINGS"),
        mode_lbl = mode.label(),
    );
    let buttons = vec![
        vec![RichButton::cb(
            ctx,
            Some("SPARKLES"),
            format!("Emojis: {}", mode.label()),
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
        "<h3>{warn} Revoke API Key</h3>\
         <p>Key <code>{prefix}</code> will immediately stop working on all requests.</p>\
         <footer>{info} You can issue a fresh key anytime from /key.</footer>",
        warn = ctx.icon("WARN"),
        info = ctx.icon("INFO"),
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
        format!("<mark>{} D1 Live</mark>", ctx.icon("VERIFIED"))
    } else {
        "In-Memory".to_string()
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
            "<details open><summary>{key} Recent Keys ({cnt})</summary>\
             <table bordered compact>\
               <tr><th>Prefix</th><th>Tier</th><th>Reqs</th><th>Status</th></tr>\
               {rows}\
             </table></details>",
            key = ctx.icon("KEY"),
            cnt = st.recent_keys.len(),
        )
    };
    let rich_html = format!(
        "<h3>{crown} Admin Panel</h3>\
         <p>{db_i} Database: {db_badge}</p>\
         <table bordered compact>\
           <tr><td>{key} Total Keys</td><td>{tot}</td></tr>\
           <tr><td>{check} Active Keys</td><td>{act}</td></tr>\
           <tr><td>{trash} Revoked Keys</td><td>{rev}</td></tr>\
           <tr><td>{stats} Total Requests</td><td>{reqs}</td></tr>\
           <tr><td>{users} Bot Users</td><td>{users_n}</td></tr>\
         </table>\
         {recent_block}\
         <details><summary>{shield} Owner Commands</summary>\
         <ul>\
           <li><code>/genkey plan label</code> — Create standalone key</li>\
           <li><code>/setplan user_id plan days</code> — Upgrade user</li>\
           <li><code>/revokekey prefix</code> — Revoke by prefix</li>\
         </ul></details>",
        crown = ctx.icon("CROWN"),
        db_i = ctx.icon("DB"),
        key = ctx.icon("KEY"),
        check = ctx.icon("CHECK"),
        trash = ctx.icon("TRASH"),
        stats = ctx.icon("STATS"),
        users = ctx.icon("USERS"),
        shield = ctx.icon("SHIELD"),
        tot = format_num(st.total_keys),
        act = format_num(st.active_keys),
        rev = format_num(st.revoked_keys),
        reqs = format_num(st.total_requests),
        users_n = format_num(st.total_bot_users),
    );
    let fallback_html = format!(
        "{crown} <b>Admin Panel</b>\nKeys: {act}/{tot} | Reqs: {reqs} | Users: {users_n}",
        crown = ctx.icon("CROWN"),
        act = format_num(st.active_keys),
        tot = format_num(st.total_keys),
        reqs = format_num(st.total_requests),
        users_n = format_num(st.total_bot_users),
    );
    let buttons = vec![
        vec![
            RichButton::cb(
                ctx,
                Some("PLUS"),
                "Mint Pro Key",
                "admin:mint:pro",
                Some(BtnStyle::Primary),
            ),
            RichButton::cb(ctx, Some("REFRESH"), "Refresh", "panel:admin", Some(BtnStyle::Success)),
        ],
        vec![
            RichButton::cb(ctx, Some("PING"), "Edge Status", "panel:status", None),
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

pub fn build_help_card(ctx: EmojiCtx, is_owner: bool) -> RichCard {
    let admin_block = if is_owner {
        format!(
            "<details><summary>{crown} Owner Tools</summary>\
             <ul>\
               <li><code>/admin</code> — Admin panel</li>\
               <li><code>/genkey plan label</code> — Mint API key</li>\
               <li><code>/setplan uid plan days</code> — Upgrade plan</li>\
               <li><code>/revokekey prefix</code> — Revoke key</li>\
             </ul></details>",
            crown = ctx.icon("CROWN"),
        )
    } else {
        String::new()
    };
    let rich_html = format!(
        "<h3>{info} Commands</h3>\
         <table bordered compact>\
           <tr><td><code>/start</code></td><td>Home &amp; onboarding</td></tr>\
           <tr><td><code>/key</code></td><td>Manage API key</td></tr>\
           <tr><td><code>/plan</code></td><td>Current plan &amp; usage</td></tr>\
           <tr><td><code>/plans</code></td><td>Plans &amp; pricing</td></tr>\
           <tr><td><code>/docs</code></td><td>Quickstart examples</td></tr>\
           <tr><td><code>/status</code></td><td>Live edge status</td></tr>\
           <tr><td><code>/settings</code></td><td>Preferences</td></tr>\
         </table>\
         {admin_block}",
        info = ctx.icon("INFO"),
    );
    let fallback_html = format!(
        "{info} <b>Commands</b>\n/start · /key · /plan · /plans · /docs · /status · /settings",
        info = ctx.icon("INFO"),
    );
    let buttons = vec![vec![RichButton::cb(
        ctx,
        Some("BACK"),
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
