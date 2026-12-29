# Test data service

A Cloudflare Worker at `https://truesight-api.kozz.dev/v1/gsi` that receives the Game State Integration data users of TrueSight Dota **agreed** to send. The app asks once, sends nothing before a yes, and has a switch in Options.

- The app removes Steam IDs, names, chat, free text and wall-clock times, and replaces the match number with a random code (`crates/truesight-adapters/src/gsi/redact.rs`). As a second barrier, the Worker refuses batches with a Steam ID or with fields named like an account or a player name; it cannot recognise a name elsewhere.
- Batches go to Workers KV with a 30-day expiration, so they delete themselves.
- The address of the sender is only used for the rate limit. It is not stored, and request logs are off.
- Nothing can be read over HTTP. Reading needs the Cloudflare account:

```bash
npx wrangler kv key list --binding BATCHES --remote --prefix gsi/2026-12-28/
npx wrangler kv key get --binding BATCHES --remote "<key>"
```

| Status | Meaning |
|---|---|
| 204 | Stored |
| 400 / 413 / 422 | Not a batch / over 256 KiB / contains an identity |
| 429 / 503 | Too many requests / storage unavailable; the app waits five minutes |

`npm test` runs the tests (Node only, no dependencies). `npx wrangler deploy` publishes. The free plan of KV allows 1,000 writes a day; the app sends one batch every two minutes while it receives game data.
