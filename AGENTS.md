# AGENTS.md

This is the file AI coding agents should read first. `AGENT.md`, `CLAUDE.md`, `GEMINI.md`, `llms.txt`, and `.github/copilot-instructions.md` point here.

Humans install the app with [README.md](README.md). Contribution steps are in [CONTRIBUTING.md](CONTRIBUTING.md). Architecture is in [docs/architecture.md](docs/architecture.md). Longer build notes are in [docs/development.md](docs/development.md).

## What this project is

AI Provider Quota is a local AI quota and agent-count viewer. The Rust binary `agentboard` collects local data. The web page and the GNOME extension only display JSON. The page and the panel read `http://127.0.0.1:38741/api/board`. That board includes the local snapshot from `GET /api/status` and any checked Agentboard sources.

The project is open to contributors. Code changes are written by AI coding agents. A person opens the issue, reviews the result, and decides what is merged.

## Commands

```bash
make test
make serve
make up
make install
make down
```

```bash
cargo check --manifest-path backend/Cargo.toml
cargo test --manifest-path backend/Cargo.toml
cargo build --release --manifest-path backend/Cargo.toml
node --check extension.js
node --check prefs.js
node --check quota.js
gjs -m tests/quota-test.js
glib-compile-schemas schemas
sh tests/install-test.sh
```

Default URL: `http://127.0.0.1:38741/`. Health check: `GET /health` returns `{"ok":true}`.

## Layout

- `backend/` — Rust collector and HTTP server
- `backend/src/sources.rs` — checked Agentboard sources for the board
- `web/index.html` — web UI, compiled into the binary
- `extension.js`, `prefs.js`, `quota.js` — GNOME panel, display only
- `scripts/select-harnesses.sh` — writes gitignored `docker-compose.override.yml` for harness folders that exist
- `docker-compose.yml` — must start even when no harness folder exists
- `tests/install-test.sh` — Docker install and mount checks
- `collector.py` — unused prototype, not the product collector

## Product rules

- Provider tokens, login stores and provider HTTP APIs are off limits except for the [optional Z.ai integration](#optional-zai-integration).
- Never open credential files or `.env` files.
- Do not invent quota percentages or reset times.
- Show a harness or provider only when it is installed.
- Keep the Rust backend as the only collector serving the board. It reads only the sanitized snapshot for GLM quota.
- Missing quota stays empty.
- Do not run, extend, or treat `collector.py` as the product collector.
- Do not copy token or API collectors named in `ACKNOWLEDGMENTS.md`.
- A remote source is another Agentboard `GET /api/status`. It is not a provider API.

## Optional Z.ai integration

Z.ai Coding Plan has no verified local quota source or allowlisted usage command. Only the opt-in GNOME integration may use a Z.ai key for personal and Team quota, under the [exact limits in SECURITY.md](SECURITY.md#optional-zai-helper).

- `prefs.js` may save or remove the dedicated manual key in GNOME Keyring.
- `zai-sync.js` may read that key or run only `opencode auth export 'Z.AI Coding Plan'` in OpenCode mode. Keep the export in memory. Never log it or fall back to an unscoped export.
- Only the helper may send authenticated requests through `zai.js`. Keep credentials out of the Rust backend, panel, web UI and snapshots.
- This exception grants no access to coding agents or CI. Use synthetic fixtures only. Never run the export or the live sync during review or tests.

## Commands the Rust backend may start

- `grok usage --json`
- `agy usage --json`
- `muse usage --json`
- `pi usage --format json`

In the Rust backend, `backend/src/cli.rs` is the only module that may start a subprocess. `backend/src/allowlist.rs` is the only backend list. Do not add `Command::new` anywhere else.

Codex quota comes from local `rollout-*.jsonl` files. No Codex subprocess is started.

## Commands an agent may run

- `make privacy` to check outgoing commits without printing matched values
- `make test`, `make serve`, `make up`, `make install`, `make down`
- `cargo check`, `cargo test`, and `cargo build` in `backend/`
- `node --check` on `extension.js`, `prefs.js`, and `quota.js`
- `gjs -m tests/quota-test.js`
- `glib-compile-schemas schemas`
- `sh tests/install-test.sh`
- `./scripts/select-harnesses.sh` and `./scripts/select-harnesses.sh --auto`
- `docker compose` build, up, and down for this project
- `curl` to `http://127.0.0.1:38741` only
- `git status`, `git diff`, and `git log`
- the four allowlisted usage commands, and only to verify quota parsing
- `agentboard` itself: `serve`, `status`, `allowlist`, `providers`, `connect`, `disconnect`

Do not run any other provider command. That includes `login`, `logout`, chat, GUI launchers, and `--help` on tools that open a window. Do not run `zcode`. Do not run `collector.py`.

## Change rules

- Do not commit unless the person asked.
- Do not publish home paths, tokens, or credential files.
- A pull request must say the code was written by AI and list the commands the agent ran.
- Follow [SECURITY.md](SECURITY.md).
