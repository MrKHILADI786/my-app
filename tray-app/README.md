# Tokens Left

A cross-platform menu bar / tray app that shows today's Anthropic API usage
and spend at a glance, with an optional desktop notification when you cross
a daily budget.

Built with [Tauri](https://tauri.app) (Rust backend + minimal HTML/JS settings UI).

## What it shows

- Tray title: `$X.XX today` — today's spend so far (UTC day boundary).
- Tray tooltip (hover): spend + total tokens, broken down by input / output /
  cache-write / cache-read tokens.
- Optional notification when today's spend reaches a budget you set.

## Important: this needs an Admin API key, not a regular one

Anthropic's Usage & Cost Reporting API — the only official source for this
data — requires an **Admin API key** (`sk-ant-admin...`), created in the
[Console under Settings → Admin API keys](https://console.anthropic.com/settings/admin-keys).
A normal `sk-ant-api...` key cannot call these endpoints.

There is currently no public API for personal claude.ai Pro/Max subscription
message limits — this app tracks **Anthropic API usage/billing**, which is a
different thing from your claude.ai chat quota. If you're only a claude.ai
subscriber with no API billing set up, this app has nothing to show you.

## Setup

Prerequisites: [Tauri's platform prerequisites](https://tauri.app/start/prerequisites/)
(Rust + Node, plus WebKitGTK on Linux).

```bash
cd tray-app
npm install
npm run tauri dev
```

On first launch, right-click the tray icon → **Settings…**, paste your Admin
API key, optionally set a daily budget alert, then **Save & refresh**. The
key is stored only in the app's local settings file on your machine — it is
never committed, logged, or sent anywhere except `api.anthropic.com`.

To build a distributable binary:

```bash
npm run tauri build
```

## Notes / limitations

- The Usage & Cost API's exact response schema isn't hard-coded here — the
  client walks the response generically for token/amount-shaped fields
  rather than binding to exact field names, since Anthropic has changed this
  schema before. If Anthropic changes it again in an incompatible way, the
  tray will show an error in its tooltip with the underlying failure.
- Refresh interval defaults to 5 minutes; configurable in Settings (minimum
  30s, mostly to avoid hammering the API — usage data itself usually lags
  by a few minutes on Anthropic's side anyway).
- Budget alerts fire at most once per UTC day.
