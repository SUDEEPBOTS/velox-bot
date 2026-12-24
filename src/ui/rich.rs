//! Telegram Bot API 10.1 Rich Message UI builder for Velox API Bot.
//!
//! Combines calm, readable typography (minimal bold, sentence case, reserved `<code>`)
//! with curated 3-pack Telegram Premium Emojis across headings, accordions, labels,
//! in-card `<tg-button>` elements, and every inline keyboard button.

use crate::bot_api::{BtnStyle, RichButton, RichCard};
use crate::config::{find_plan, AppConfig, PlanSpec, PLANS};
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
        buttons.push(vec![
            RichButton::cb(ctx, Some("BACK"), "Back", "panel:start", None),
            RichButton::cb(ctx, Some("DIAMOND"), "View Plan", "panel:plan", None),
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
            RichButton::cb(ctx, Some("DIAMOND"), "View Plan", "panel:plan", None),
        ]);
        buttons.push(vec![RichButton::cb(
            ctx,
            Some("BACK"),
            "Back",
            "panel:start",
            None,
        )]);
    } else {
        buttons.push(vec![RichButton::cb(
            ctx,
            Some("PLUS"),
            "Generate Key",
            "key:claim",
            Some(BtnStyle::Primary),
        )]);
        buttons.push(vec![
            RichButton::cb(ctx, Some("BACK"), "Back", "panel:start", None),
            RichButton::cb(ctx, Some("DIAMOND"), "View Plan", "panel:plan", None),
        ]);
    }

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

    let mut buttons = vec![vec![RichButton::cb(
        ctx,
        Some("FIRE"),
        "Explore Plans",
        "panel:plans",
        Some(BtnStyle::Primary),
    )]];
    if plan.id == "free" {
        buttons.push(vec![RichButton::cb(
            ctx,
            Some("REFRESH"),
            "Renew Free Plan",
            "plan:renew",
            Some(BtnStyle::Success),
        )]);
    }
    buttons.push(vec![
        RichButton::cb(ctx, Some("BACK"), "Back", "panel:start", None),
        RichButton::cb(ctx, Some("REFRESH"), "Refresh", "panel:plan", None),
    ]);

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
        RichButton::url(ctx, Some("CHAT"), "Support", &cfg.support_url, Some(BtnStyle::Success)),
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
    let js = "npm install velox-client\n\
              // Store VELOX_API_KEY in .env\n\
              import { VeloxClient } from \"velox-client\";\n\
              const client = new VeloxClient(process.env.VELOX_API_KEY);\n\
              const res = await client.search(\"espresso\");";
    let py = "pip install py-calls\n\
              from pytgcalls.velox import VeloxClient, extract_audio_url\n\
              client = VeloxClient()  # reads VELOX_API_KEY from env\n\
              data = await client.resolve(\"espresso\")\n\
              audio_url = extract_audio_url(data)";

    let rich_html = format!(
        "<h3>{box_i} Quickstart</h3>\
         <p>Base URL: <code>{api}</code></p>\
         <details open><summary>{bolt} cURL</summary>\
         <pre><code class=\"language-bash\">{curl_e}</code></pre></details>\
         <details><summary>{star} Node.js / TS (npm)</summary>\
         <pre><code class=\"language-js\">{js_e}</code></pre></details>\
         <details><summary>{cpu} Rust (velox-client)</summary>\
         <pre><code class=\"language-rust\">{rust_e}</code></pre></details>\
         <details><summary>{sparkles} Python (REST · py-calls · fastvc)</summary>\
         <pre><code class=\"language-python\">{py_e}</code></pre>\
         <p>Voice/VC packages: <code>pip install py-calls</code> · <code>pip install fastvc</code></p></details>\
         <footer>{shield} Store VELOX_API_KEY in .env using dotenv, python-dotenv, or dotenvy.</footer>",
        box_i = ctx.icon("BOX"),
        bolt = ctx.icon("BOLT"),
        star = ctx.icon("STAR"),
        cpu = ctx.icon("CPU"),
        sparkles = ctx.icon("SPARKLES"),
        shield = ctx.icon("SHIELD"),
        api = escape_html(&cfg.api_base_url),
        curl_e = escape_html(&curl),
        js_e = escape_html(js),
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

/// Clean public Status card — zero backend internals exposed.
pub fn build_status_card(
    ctx: EmojiCtx,
    health: &ApiHealth,
    ram_mb: u64,
    total_requests: u64,
) -> RichCard {
    let badge = if health.online {
        format!("<mark>{} Online</mark>", ctx.icon("VERIFIED"))
    } else {
        format!("<mark>{} Degraded</mark>", ctx.icon("WARN"))
    };
    let rich_html = format!(
        "<h3>{ping} Service Status</h3>\
         <p>{badge}</p>\
         <table bordered compact>\
           <tr><td>{bolt} Ping</td><td>{lat} ms</td></tr>\
           <tr><td>{timer} Uptime</td><td>{up}</td></tr>\
           <tr><td>{cpu} RAM Usage</td><td>{ram_mb} MB</td></tr>\
           <tr><td>{stats} Total Requests</td><td>{reqs}</td></tr>\
         </table>",
        ping = ctx.icon("PING"),
        bolt = ctx.icon("BOLT"),
        timer = ctx.icon("TIMER"),
        cpu = ctx.icon("CPU"),
        stats = ctx.icon("STATS"),
        lat = health.latency_ms,
        up = format_uptime(health.uptime_sec),
        reqs = format_num(total_requests),
    );
    let fallback_html = format!(
        "{ping} <b>Service Status</b>\n\
         Ping: {lat} ms\n\
         Uptime: {up}\n\
         RAM: {ram_mb} MB\n\
         Total Requests: {reqs}",
        ping = ctx.icon("PING"),
        lat = health.latency_ms,
        up = format_uptime(health.uptime_sec),
        reqs = format_num(total_requests),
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

/// Developer Settings — IP whitelist, monthly free-plan renewal alerts (default ON),
/// quota alerts (default ON), and quick renewal.
pub fn build_settings_card(ctx: EmojiCtx, user: &BotUserRecord) -> RichCard {
    let ip_disp = if user.ip_whitelist.trim().is_empty() {
        "Any IP".to_string()
    } else {
        escape_html(&user.ip_whitelist)
    };
    let renew_lbl = if user.renew_notify { "ON" } else { "OFF" };
    let quota_lbl = if user.quota_notify { "ON" } else { "OFF" };
    let rich_html = format!(
        "<h3>{set} Developer Settings</h3>\
         <table bordered compact>\
           <tr><td>{shield} IP Whitelist</td><td>{ip_disp}</td></tr>\
           <tr><td>{loop_i} Renewal Alerts</td><td>{renew_lbl}</td></tr>\
           <tr><td>{stats} Quota Alerts (80%)</td><td>{quota_lbl}</td></tr>\
           <tr><td>{lock} Key Storage</td><td>SHA-256 Hash</td></tr>\
         </table>\
         <footer>{info} Update IPs anytime with <code>/setip 1.2.3.4</code> or <code>/setip clear</code>. Monthly free-plan renewal alerts are ON by default.</footer>",
        set = ctx.icon("SETTINGS"),
        shield = ctx.icon("SHIELD"),
        loop_i = ctx.icon("LOOP"),
        stats = ctx.icon("STATS"),
        lock = ctx.icon("LOCK"),
        info = ctx.icon("INFO"),
    );
    let fallback_html = format!(
        "{set} <b>Developer Settings</b>\n\
         IP Whitelist: {ip_disp}\n\
         Renewal Alerts: {renew_lbl}\n\
         Quota Alerts: {quota_lbl}",
        set = ctx.icon("SETTINGS"),
    );
    let mut buttons = vec![
        vec![
            RichButton::cb(
                ctx,
                Some("LOOP"),
                format!("Renewal Alerts: {renew_lbl}"),
                "settings:renew:toggle",
                if user.renew_notify {
                    Some(BtnStyle::Success)
                } else {
                    None
                },
            ),
            RichButton::cb(
                ctx,
                Some("STATS"),
                format!("Quota Alerts: {quota_lbl}"),
                "settings:quota:toggle",
                if user.quota_notify {
                    Some(BtnStyle::Success)
                } else {
                    None
                },
            ),
        ],
        vec![
            RichButton::cb(
                ctx,
                Some("REFRESH"),
                "Renew Free Plan",
                "plan:renew",
                Some(BtnStyle::Primary),
            ),
            RichButton::cb(ctx, Some("SHIELD"), "IP Guide", "settings:ip:guide", None),
        ],
    ];
    if !user.ip_whitelist.trim().is_empty() {
        buttons.push(vec![RichButton::cb(
            ctx,
            Some("TRASH"),
            "Clear IP Whitelist",
            "settings:ip:clear",
            Some(BtnStyle::Danger),
        )]);
    }
    buttons.push(vec![
        RichButton::cb(ctx, Some("KEY"), "API Key", "panel:key", None),
        RichButton::cb(ctx, Some("BACK"), "Back", "panel:start", None),
    ]);
    RichCard {
        rich_html,
        fallback_html,
        buttons,
        premium_used: ctx.premium,
    }
}

/// Ghost Mode welcome/quick-help card returned when someone mentions `@Apiveloxbot`
/// in any Telegram group (even without adding the bot!).
pub fn build_guest_card(ctx: EmojiCtx, cfg: &AppConfig, query: &str, health: &ApiHealth, ram_mb: u64, total_requests: u64) -> RichCard {
    let q = query.trim().to_ascii_lowercase();
    let bot_url = format!("https://t.me/{}", cfg.bot_username);

    if q.contains("doc") || q.contains("code") || q.contains("sdk") || q.contains("curl") || q.contains("rust") || q.contains("python") || q.contains("node") || q.contains("js") {
        let base = escape_html(&cfg.api_base_url);
        let rich_html = format!(
            "<h3>{box_i} {name} Quickstart</h3>\
             <ul>\
               <li>Base URL: <code>{base}</code></li>\
               <li>Auth: <code>Authorization: Bearer $VELOX_API_KEY</code></li>\
               <li>Endpoints: <code>/api/search</code>, <code>/api/resolve</code>, <code>/api/stream</code>, <code>/api/quota</code></li>\
             </ul>\
             <pre><code class=\"language-bash\">curl -H \"Authorization: Bearer $VELOX_API_KEY\" \"{base}/api/search?q=espresso\"</code></pre>",
            box_i = ctx.icon("BOX"),
            name = escape_html(&cfg.bot_name),
        );
        let fallback_html = format!(
            "{box_i} <b>{name} Quickstart</b>\nBase: <code>{base}</code>\nAuth: <code>Authorization: Bearer $VELOX_API_KEY</code>",
            box_i = ctx.icon("BOX"),
            name = escape_html(&cfg.bot_name),
        );
        return RichCard {
            rich_html,
            fallback_html,
            buttons: vec![vec![
                RichButton::url(ctx, Some("KEY"), "Get API Key", format!("{bot_url}?start=key"), Some(BtnStyle::Primary)),
                RichButton::url(ctx, Some("BOX"), "Rust SDK", &cfg.docs_url, None),
            ]],
            premium_used: ctx.premium,
        };
    }

    if q.contains("plan") || q.contains("price") || q.contains("pricing") || q.contains("quota") {
        let mut rows = String::new();
        for p in PLANS.iter().filter(|p| p.id != "custom") {
            rows.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                p.name,
                format_num(p.rpm),
                format_num(p.rpd),
                if p.id == "free" { "Free" } else { p.price_inr },
            ));
        }
        let rich_html = format!(
            "<h3>{diamond} {name} Plans</h3>\
             <table bordered compact>\
               <tr><th>Plan</th><th>RPM</th><th>RPD</th><th>Price</th></tr>\
               {rows}\
             </table>",
            diamond = ctx.icon("DIAMOND"),
            name = escape_html(&cfg.bot_name),
        );
        let fallback_html = format!(
            "{diamond} <b>{name} Plans</b>\nFree: 20 RPM / 750 RPD\nStarter: 75 RPM / 10k RPD (₹149)\nPro: 150 RPM / 25k RPD (₹298)\nUltra: 600 RPM / 150k RPD (₹798)",
            diamond = ctx.icon("DIAMOND"),
            name = escape_html(&cfg.bot_name),
        );
        return RichCard {
            rich_html,
            fallback_html,
            buttons: vec![vec![
                RichButton::url(ctx, Some("DIAMOND"), "Explore Plans", format!("{bot_url}?start=plans"), Some(BtnStyle::Primary)),
                RichButton::url(ctx, Some("CHAT"), "Support", &cfg.support_url, None),
            ]],
            premium_used: ctx.premium,
        };
    }

    if q.contains("status") || q.contains("ping") || q.contains("up") {
        let mut c = build_status_card(ctx, health, ram_mb, total_requests);
        c.buttons = vec![vec![RichButton::url(
            ctx,
            Some("KEY"),
            "Open Bot",
            format!("{bot_url}?start=status"),
            Some(BtnStyle::Primary),
        )]];
        return c;
    }

    // Default Ghost Mode welcome (bare `@Apiveloxbot`, `hi`, `hello`, `key`, etc.)
    let greeting = if q.is_empty() || q == "hi" || q == "hello" || q == "hey" || q == "hii" || q == "start" {
        "Hey! Welcome to"
    } else {
        "Welcome to"
    };
    let rich_html = format!(
        "<h3>{bolt} {greeting} {name}</h3>\
         <p>Fast media search &amp; direct audio/video streaming API. Open a private chat to grab your free API key, explore plans, or read docs.</p>",
        bolt = ctx.icon("BOLT"),
        name = escape_html(&cfg.bot_name),
    );
    let fallback_html = format!(
        "{bolt} <b>{greeting} {name}</b>\nOpen the bot in DM to get your free API key and explore plans.",
        bolt = ctx.icon("BOLT"),
        name = escape_html(&cfg.bot_name),
    );
    RichCard {
        rich_html,
        fallback_html,
        buttons: vec![
            vec![
                RichButton::url(ctx, Some("PLAY"), "Open Home", format!("{bot_url}?start=home"), Some(BtnStyle::Primary)),
                RichButton::url(ctx, Some("KEY"), "Get API Key", format!("{bot_url}?start=key"), Some(BtnStyle::Success)),
            ],
            vec![
                RichButton::url(ctx, Some("DIAMOND"), "Plans", format!("{bot_url}?start=plans"), None),
                RichButton::url(ctx, Some("BOX"), "Docs", format!("{bot_url}?start=docs"), None),
            ],
        ],
        premium_used: ctx.premium,
    }
}

/// Animated `✨ Thinking… Xs` card shown while the AI generates a Rich Message response.
pub fn build_thinking_card(ctx: EmojiCtx, elapsed_tenths: u64) -> RichCard {
    let label = if elapsed_tenths == 0 {
        format!("{} Thinking…", ctx.icon("SPARKLES"))
    } else {
        let secs = elapsed_tenths / 10;
        let frac = elapsed_tenths % 10;
        if secs == 0 {
            format!("{} Thinking… 0.{frac}s", ctx.icon("SPARKLES"))
        } else {
            format!("{} Thinking… {secs}s", ctx.icon("SPARKLES"))
        }
    };
    RichCard {
        rich_html: format!("<p>{label}</p>"),
        fallback_html: label,
        buttons: Vec::new(),
        premium_used: ctx.premium,
    }
}

/// Convert safe Markdown from AI output (fenced code blocks with language tags,
/// bullet lists, headings, `**bold**`, and inline `` `code` ``) into Telegram
/// Bot API 10.1 Rich Message HTML so every code block gets native syntax highlighting
/// and a 1-tap copy button!
pub fn ai_markdown_to_rich_html(md: &str) -> String {
    let mut out = String::with_capacity(md.len() + 128);
    let mut in_code = false;
    let mut code_lang = String::new();
    let mut code_buf: Vec<&str> = Vec::new();
    let mut in_list = false;

    for raw_line in md.lines() {
        let trimmed = raw_line.trim_start();
        if let Some(after) = trimmed.strip_prefix("```") {
            if in_code {
                let body = escape_html(&code_buf.join("\n"));
                if code_lang.is_empty() {
                    out.push_str(&format!("<pre><code>{body}</code></pre>"));
                } else {
                    out.push_str(&format!(
                        "<pre><code class=\"language-{}\">{body}</code></pre>",
                        escape_html(&code_lang)
                    ));
                }
                code_buf.clear();
                code_lang.clear();
                in_code = false;
            } else {
                if in_list {
                    out.push_str("</ul>");
                    in_list = false;
                }
                code_lang = after
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                    .collect();
                in_code = true;
            }
            continue;
        }
        if in_code {
            code_buf.push(raw_line);
            continue;
        }

        if trimmed.is_empty() {
            if in_list {
                out.push_str("</ul>");
                in_list = false;
            }
            continue;
        }

        if let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .or_else(|| trimmed.strip_prefix("• "))
        {
            if !in_list {
                out.push_str("<ul>");
                in_list = true;
            }
            out.push_str(&format!("<li>{}</li>", format_inline_md(rest)));
            continue;
        }

        if in_list {
            out.push_str("</ul>");
            in_list = false;
        }

        if let Some(q) = trimmed.strip_prefix("> ") {
            out.push_str(&format!("<blockquote>{}</blockquote>", format_inline_md(q)));
        } else if let Some(h) = trimmed
            .strip_prefix("### ")
            .or_else(|| trimmed.strip_prefix("## "))
            .or_else(|| trimmed.strip_prefix("# "))
        {
            out.push_str(&format!("<h4>{}</h4>", format_inline_md(h)));
        } else {
            out.push_str(&format!("<p>{}</p>", format_inline_md(trimmed)));
        }
    }

    if in_list {
        out.push_str("</ul>");
    }
    if in_code && !code_buf.is_empty() {
        let body = escape_html(&code_buf.join("\n"));
        out.push_str(&format!("<pre><code>{body}</code></pre>"));
    }
    if out.is_empty() {
        out.push_str(&format!("<p>{}</p>", escape_html(md.trim())));
    }
    out
}

fn format_inline_md(line: &str) -> String {
    let mut out = String::with_capacity(line.len() + 16);
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '`' {
            let mut buf = String::new();
            let mut closed = false;
            for n in chars.by_ref() {
                if n == '`' {
                    closed = true;
                    break;
                }
                buf.push(n);
            }
            if closed {
                out.push_str(&format!("<code>{}</code>", escape_html(&buf)));
            } else {
                out.push('`');
                out.push_str(&escape_html(&buf));
            }
        } else if c == '*' && chars.peek() == Some(&'*') {
            chars.next();
            let mut buf = String::new();
            let mut closed = false;
            while let Some(n) = chars.next() {
                if n == '*' && chars.peek() == Some(&'*') {
                    chars.next();
                    closed = true;
                    break;
                }
                buf.push(n);
            }
            if closed && !buf.is_empty() {
                out.push_str(&format!("<b>{}</b>", escape_html(&buf)));
            } else {
                out.push_str("**");
                out.push_str(&escape_html(&buf));
            }
        } else {
            match c {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                '"' => out.push_str("&quot;"),
                _ => out.push(c),
            }
        }
    }
    out
}

/// Pick 2 relevant premium emoji keys from the verified 3-pack registry based on topic.
fn pick_ai_emoji_pair(query: &str, answer: &str) -> (&'static str, &'static str) {
    let hay = format!("{query} {answer}").to_ascii_lowercase();
    if hay.contains("key") || hay.contains("auth") || hay.contains(".env") || hay.contains("bearer") {
        ("KEY", "SHIELD")
    } else if hay.contains("plan") || hay.contains("price") || hay.contains("quota") || hay.contains("rpm") {
        ("DIAMOND", "STAR")
    } else if hay.contains("npm") || hay.contains("node") || hay.contains("python") || hay.contains("py-calls") || hay.contains("fastvc") || hay.contains("rust") {
        ("CPU", "BOLT")
    } else if hay.contains("music") || hay.contains("audio") || hay.contains("stream") || hay.contains("track") || hay.contains("video") {
        ("MUSIC", "HEADPHONES")
    } else if hay.contains("status") || hay.contains("ping") || hay.contains("health") || hay.contains("uptime") {
        ("PING", "CHECK")
    } else if hay.contains("code") || hay.contains("sdk") || hay.contains("endpoint") || hay.contains("curl") {
        ("BOX", "SPARKLES")
    } else {
        ("SPARKLES", "BOLT")
    }
}

/// Sleek English maintenance-mode notice shown to non-owner users while the bot is being built.
pub fn build_maintenance_card(ctx: EmojiCtx) -> RichCard {
    let rich_html = format!(
        "<h3>{warn} Under Maintenance</h3>\
         <p>This bot is currently being built and updated, so it is not publicly accessible right now.</p>\
         <footer>{shield} Access is temporarily restricted to the owner. Please check back soon.</footer>",
        warn = ctx.icon("WARN"),
        shield = ctx.icon("SHIELD"),
    );
    let fallback_html = format!(
        "{warn} <b>Under Maintenance</b>\n\n\
         This bot is currently being built and is not publicly accessible right now. Please check back soon.",
        warn = ctx.icon("WARN"),
    );
    RichCard {
        rich_html,
        fallback_html,
        buttons: Vec::new(),
        premium_used: ctx.premium,
    }
}

/// Sleek, uncluttered AI response card with native copyable code blocks,
/// context-matched premium emojis, collapsible detail block for long answers,
/// and NO repetitive buttons on every reply.
pub fn build_ai_reply_card(
    ctx: EmojiCtx,
    cfg: &AppConfig,
    query: &str,
    answer: &str,
) -> RichCard {
    let (e1, e2) = pick_ai_emoji_pair(query, answer);
    let body_rich = ai_markdown_to_rich_html(answer);
    let body_wrapped = if answer.chars().count() > 1400 {
        format!(
            "<details><summary>{info} Expand Full Answer</summary>{body_rich}</details>",
            info = ctx.icon("INFO"),
        )
    } else {
        body_rich
    };
    let rich_html = format!(
        "<p>{ic1} <b>{name}</b> {ic2}</p>{body_wrapped}",
        ic1 = ctx.icon(e1),
        ic2 = ctx.icon(e2),
        name = escape_html(&cfg.bot_name),
    );
    let fallback_html = format!(
        "{ic1} <b>{name}</b>\n\n{txt}",
        ic1 = ctx.icon(e1),
        name = escape_html(&cfg.bot_name),
        txt = escape_html(answer),
    );
    RichCard {
        rich_html,
        fallback_html,
        buttons: Vec::new(),
        premium_used: ctx.premium,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_markdown_code_blocks_to_rich_html() {
        let md = "Install:\n```bash\nnpm install velox-client\n```\n- **Auth:** `Bearer`";
        let html = ai_markdown_to_rich_html(md);
        assert!(html.contains("<pre><code class=\"language-bash\">npm install velox-client</code></pre>"));
        assert!(html.contains("<ul><li><b>Auth:</b> <code>Bearer</code></li></ul>"));
    }
}

/// Summary card after Owner `/broadcast` or `/fbroadcast`.
pub fn build_broadcast_summary_card(
    ctx: EmojiCtx,
    mode_label: &str,
    sent: usize,
    failed: usize,
    total: usize,
) -> RichCard {
    let rich_html = format!(
        "<h3>{meg} Broadcast Complete</h3>\
         <table bordered compact>\
           <tr><td>{gear} Mode</td><td>{mode_label}</td></tr>\
           <tr><td>{check} Delivered</td><td>{sent}</td></tr>\
           <tr><td>{warn} Failed / Blocked</td><td>{failed}</td></tr>\
           <tr><td>{users} Total Users</td><td>{total}</td></tr>\
         </table>",
        meg = ctx.icon("MEGAPHONE"),
        gear = ctx.icon("GEAR"),
        check = ctx.icon("CHECK"),
        warn = ctx.icon("WARN"),
        users = ctx.icon("USERS"),
    );
    let fallback_html = format!(
        "{meg} <b>Broadcast Complete</b>\nMode: {mode_label}\nDelivered: {sent}/{total} | Failed: {failed}",
        meg = ctx.icon("MEGAPHONE"),
    );
    RichCard {
        rich_html,
        fallback_html,
        buttons: vec![vec![RichButton::cb(
            ctx,
            Some("CROWN"),
            "Admin Panel",
            "panel:admin",
            Some(BtnStyle::Primary),
        )]],
        premium_used: ctx.premium,
    }
}

/// Monthly free-plan renewal reminder card pushed automatically when a cycle expires.
pub fn build_renewal_reminder_card(ctx: EmojiCtx) -> RichCard {
    let rich_html = format!(
        "<h3>{loop_i} Monthly Free Plan Renewal</h3>\
         <p>Your 30-day Free plan cycle has ended. Tap below to renew instantly for another 30 days at no cost.</p>\
         <footer>{info} You can turn off these reminders anytime in /settings.</footer>",
        loop_i = ctx.icon("LOOP"),
        info = ctx.icon("INFO"),
    );
    let fallback_html = format!(
        "{loop_i} <b>Monthly Free Plan Renewal</b>\nTap Renew Free Plan to continue for another 30 days.",
        loop_i = ctx.icon("LOOP"),
    );
    RichCard {
        rich_html,
        fallback_html,
        buttons: vec![vec![
            RichButton::cb(ctx, Some("REFRESH"), "Renew Free Plan", "plan:renew", Some(BtnStyle::Success)),
            RichButton::cb(ctx, Some("SETTINGS"), "Settings", "panel:settings", None),
        ]],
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
    let maint_badge = if st.maintenance {
        format!("<mark>{} ON (Owner Only)</mark>", ctx.icon("WARN"))
    } else {
        "OFF (Public)".to_string()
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
           <tr><td>{warn} Maintenance</td><td>{maint_badge}</td></tr>\
           <tr><td>{key} Total Keys</td><td>{tot}</td></tr>\
           <tr><td>{check} Active Keys</td><td>{act}</td></tr>\
           <tr><td>{trash} Revoked Keys</td><td>{rev}</td></tr>\
           <tr><td>{stats} Total Requests</td><td>{reqs}</td></tr>\
           <tr><td>{users} Bot Users</td><td>{users_n}</td></tr>\
         </table>\
         {recent_block}\
         <details><summary>{shield} Owner Commands</summary>\
         <ul>\
           <li><code>/maintenance on|off</code> — Toggle maintenance lock</li>\
           <li><code>/broadcast</code> — Copy broadcast (no forward tag)</li>\
           <li><code>/broadcast fwd</code> / <code>/fbroadcast</code> — Forwarded broadcast</li>\
           <li><code>/genkey plan label</code> — Create standalone key</li>\
           <li><code>/setplan user_id plan days</code> — Upgrade user</li>\
           <li><code>/revokekey prefix</code> — Revoke by prefix</li>\
         </ul></details>",
        crown = ctx.icon("CROWN"),
        db_i = ctx.icon("DB"),
        warn = ctx.icon("WARN"),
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
                Some("WARN"),
                if st.maintenance {
                    "Maintenance: ON"
                } else {
                    "Maintenance: OFF"
                },
                "admin:maint:toggle",
                if st.maintenance {
                    Some(BtnStyle::Danger)
                } else {
                    None
                },
            ),
            RichButton::cb(
                ctx,
                Some("PLUS"),
                "Mint Pro Key",
                "admin:mint:pro",
                Some(BtnStyle::Primary),
            ),
        ],
        vec![
            RichButton::cb(ctx, Some("REFRESH"), "Refresh", "panel:admin", Some(BtnStyle::Success)),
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
               <li><code>/maintenance on|off</code> — Toggle maintenance</li>\
               <li><code>/broadcast</code> — Copy broadcast (no tag)</li>\
               <li><code>/broadcast fwd</code> — Forwarded broadcast</li>\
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
