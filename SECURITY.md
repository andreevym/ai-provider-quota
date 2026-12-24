# Security

## What AI Provider Quota does not do

The Docker backend does not read or use provider tokens. The collector command is `agentboard`. Existing CLI credentials stay inside the official CLI. `agentboard` never opens credential files and never sends a token anywhere.

## Optional Z.ai helper

The only exception to the provider token and API restrictions is the optional GNOME integration for personal and Team Z.ai Coding Plan quota. No verified local usage source is available for these limits. The exception applies outside Docker only after the user selects a source in Agents preferences.

- **Manual mode** — Preferences may save or delete a dedicated Z.ai key in GNOME Keyring. The helper reads it there.
- **OpenCode mode** — Only `zai-sync.js` may run `opencode auth export 'Z.AI Coding Plan'`. Use a single active key. Keep the export in memory and never log it, persist it, or copy it to the keyring. Disconnecting leaves OpenCode unchanged.

The helper may send the key only to `https://api.z.ai` via GET with redirects disabled. Only these requests are allowed.

| Path | Purpose |
| --- | --- |
| `/api/monitor/usage/quota/limit` | Read personal quota |
| `/api/biz/customer/getCustomerInfo` | Select a single active Team project |
| `/api/monitor/usage/quota/limit?type=2` | Read Team quota with organization and project headers |

Never read credential files or ZCode credentials. Never paste a key into a terminal or web form. Only plan type, numeric usage, reset times, fetch time and status codes go to `~/.zcode/agentboard-zai.json`. Keep keys, raw responses, membership data and IDs out of logs and snapshots. The backend ignores snapshots after five minutes. Other connected sources may see these quota figures.

The backend allowlist remains unchanged. Coding agents and CI must use synthetic fixtures without live credentials, exports or provider requests.

## Allowlisted commands

The backend may start only these subprocesses:

| Command | Purpose |
| --- | --- |
| `grok usage --json` | Grok quota |
| `agy usage --json` | Antigravity quota |
| `muse usage --json` | Muse quota |
| `pi usage --format json` | Pi quota |

`backend/src/cli.rs` rejects every other command before spawn. Codex quota is read from local `rollout-*.jsonl` files. No Codex subprocess is started.

Restrict the set further with `AGENTBOARD_ALLOW`.

## Local server

`agentboard serve` binds `127.0.0.1` by default. A public bind is refused unless `AGENTBOARD_BIND_PUBLIC=1`. The Docker image sets that flag because Compose publishes the port on `127.0.0.1` only.

State-changing `POST` requests require the header `X-Agentboard: 1`. The server also rejects requests whose `Host` is not localhost.

`GET /api/status` has no login. Do not publish port `38741` on a public interface.

## Sources

A saved source is another Agentboard address. The checker calls `GET /api/status` on that address and saves the source only when the reply has `privacy.readsTokens` and `privacy.usesUserToken` set to `false`, plus `providers` and `harnesses` arrays. A source that does not answer, or that answers in another format, stays empty. The checker does not read provider tokens and does not call a provider HTTP API.

Connect and disconnect apply only to the first local source.

## Docker

The base Compose file does not require any harness directory. `scripts/select-harnesses.sh` mounts only the local folders that exist. Codex, ZCode, Antigravity, Claude, and Cursor are mounted read-only. Grok is mounted read-write because the allowlisted `grok usage --json` command writes its own runtime socket. Other harness folders stay read-only.

The container drops to the host user id so an official CLI can use its existing local login. `agentboard` still must not open credential files inside those directories. Do not publish port `38741` on a public interface.

## Reporting

Report a vulnerability privately through GitHub Security Advisories for this repository. Do not open a public issue that contains tokens, credential files, or home-directory paths.
