# ⚡ Velox API Bot

Developer self-service Telegram bot for **[Velox API](https://velox.yukiapi.site)** built in **Rust** with **Telegram Bot API 10.1 Rich Messages**, curated 3-pack **Premium Emojis**, and direct **Cloudflare D1 (`KEYS_DB`)** integration.

## ✨ Highlights

- **Bot API 10.1 Rich Messages:** Native `<table>`, collapsible `<details>` accordions, live `<input type="checkbox">` checklists, `<mark>` status badges, inline `<tg-button-row>` CTAs, and syntax-highlighted `<pre><code>` blocks — with automatic graceful fallback to standard HTML.
- **3-Pack Premium Emojis:** Verified custom emoji IDs from `Musiciconis`, `StatusPackNew`, and `SoLo_HaMiD` with adaptive `auto` / `premium` / `standard` display modes and automatic plain-Unicode fallback.
- **Direct Cloudflare D1 (`KEYS_DB`):** Parameterized SQL matching `velox.yukiapi.site`'s exact `api_keys` schema (`vx_live_<48hex>` + lowercase SHA-256 `key_hash` + masked `key_prefix`). Plaintext secrets are shown once on create/rotate and never stored.
- **Native 1-Tap Copy:** Bot API `copy_text` inline buttons for API keys and cURL snippets.
- **Live Edge Probe:** Real-time `/health` monitoring showing edge latency, engine, uptime, and warm cache counts.
- **Owner Console (`/admin`):** Live `KEYS_DB` stats, `/genkey`, `/setplan`, and `/revokekey`.

## Commands

| Command | Description |
| :--- | :--- |
| `/start` | Branded welcome card, live edge status, and 2-step onboarding checklist |
| `/key` | View masked key prefix, create, rotate, or revoke your API key |
| `/plan` | Current plan table with live quota meter |
| `/plans` | Expandable plan accordions with inline purchase CTAs & quota comparison matrix |
| `/docs` | Quickstart examples for cURL, Rust (`velox-client`), and Python |
| `/status` | Live probe of `velox.yukiapi.site/health` |
| `/settings` | Emoji display mode & security preferences |
| `/admin` | Owner-only `KEYS_DB` console |

## Quick Start

```bash
cp .env.example .env
# Fill in BOT_TOKEN, OWNER_ID, and Cloudflare D1 credentials
cargo run --release
```

## Security

- Store `BOT_TOKEN`, `CF_API_TOKEN`, and `VELOX_API_KEY` only in `.env` or secret managers.
- Only SHA-256 hashes (`key_hash`) and masked prefixes (`key_prefix`) are persisted in D1.
