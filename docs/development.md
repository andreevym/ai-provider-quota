# Development

AI Provider Quota is a local viewer. The Rust binary `agentboard` collects data. The web page and the GNOME extension display JSON from the local server. Architecture and the JSON contract are in [architecture.md](architecture.md).

## Privacy

The flags below describe the Rust backend. The optional [Z.ai helper](../SECURITY.md#optional-zai-helper) handles authentication separately.

- `privacy.readsTokens` is always `false`
- `privacy.usesUserToken` is always `false`
- Connect and disconnect only flip a local flag. They do not call a provider API and do not read a token.
- Official CLIs may use their own login internally. `agentboard` does not open those credential files.
- A checked source is another Agentboard `GET /api/status`. It is not a provider API.

## Allowlisted commands

| Command | When |
| --- | --- |
| `grok usage --json` | Grok is installed and connected |
| `agy usage --json` | Antigravity CLI is installed and connected |
| `muse usage --json` | Muse is installed and connected |
| `pi usage --format json` | Pi is installed and connected |

Codex quota is read from local `rollout-*.jsonl` files. No Codex subprocess is started. Any other command is rejected before it runs.

`AGENTBOARD_ALLOW=grok,agy` limits which ids are shown and which of those commands can run. Aliases: `agy` = `antigravity`, `zcode` = `glm`.

## What appears

A harness is shown only when it is installed: Codex, Grok, Antigravity, ZCode, Claude Code, Cursor Agent, and OpenCode when a binary or local data directory exists; Muse, Pi, Cline, Continue, and DeepSeek when the binary exists.

A provider row is shown only when an installed harness maps to it. Codex quota comes from local session logs. Grok, Antigravity, Muse, and Pi quota come from allowlisted usage commands. GLM reads five-hour and weekly limits from the optional Z.ai helper. Claude Code and Cursor currently show agent counts; remaining quota stays empty. Missing quota stays empty.

Inside Docker, Compose sets `AGENTBOARD_GROK=/host/.grok/bin/grok` when that install exists, and the process runs as the host user. If Compose starts with the fallback uid `10001`, the entrypoint uses the owner of the mounted host folders instead. The Grok data folder is mounted read-write because `grok usage` writes its own runtime socket. `grok usage --json` may wait for the Grok background service, so the collector allows up to 30 seconds. Antigravity, Muse, and Pi quota commands run when their binaries are available to the container or when `make serve` is used on the host.

## Make targets

```bash
make up        # mount every found folder and start Docker
make install   # ask which found folders to mount, then start Docker
make down
make serve     # host binary, full local CLI access
make test
```

`scripts/select-harnesses.sh` writes `docker-compose.override.yml`. That file is gitignored. A missing folder is skipped. Compose merges the override volumes with the base file, which always mounts only the state volume and `/proc`.

## Host binary

```bash
cd backend
cargo build --release
./target/release/agentboard serve
```

```bash
./target/release/agentboard status --pretty
./target/release/agentboard allowlist
./target/release/agentboard providers
./target/release/agentboard connect grok
./target/release/agentboard disconnect grok
```

Default listen address: `127.0.0.1:38741`. A public bind is refused unless `AGENTBOARD_BIND_PUBLIC=1`.

State-changing POST requests require the header `X-Agentboard: 1`.

The web page and the GNOME panel read `GET /api/board`. The local collector snapshot remains `GET /api/status`.

## GNOME

The panel is optional. `make up` and `make install` do not install it. It is not published on extensions.gnome.org. The current build targets GNOME Shell 49. The extension uuid stays `codex-offline@local`. The top bar style is a panel setting: quota, Agents, both, or icon only. Quota on the bar shows only providers that returned a remaining value.

Install it only after `http://127.0.0.1:38741/health` returns `{"ok":true}`:

1. Create `~/.local/share/gnome-shell/extensions/codex-offline@local/`.
2. Copy `metadata.json`, `extension.js`, `prefs.js`, `quota.js`, `zai.js`, `stylesheet.css`, `schemas/`, and `icons/` into that directory.
3. Run `glib-compile-schemas` in the copied `schemas` directory.
4. Ensure GJS can load Secret 1 and Soup 3 for preferences, then enable the extension.
5. For GLM quota, run `make install-zai` as the desktop user and select the key source in Agents preferences.

The panel reads `GET /api/board` from the first source address. The default address is `127.0.0.1:38741`. The panel does not start provider commands. Use the web page to connect providers or the GNOME preferences to configure local GLM quota.

On Wayland, a changed extension is loaded after logout and login. Do not disable the live extension while the session is in use.

## Environment

- `CODEX_HOME` — default `~/.codex`
- `GROK_HOME` — default `~/.grok`
- `ZCODE_HOME` — default `~/.zcode`
- `ANTIGRAVITY_HOME` — default `~/.gemini/antigravity`
- `AGENTBOARD_ADDR` — bind address
- `AGENTBOARD_STATE` — local connections file
- `AGENTBOARD_ALLOW` — comma-separated allowlist restriction
- `AGENTBOARD_BIND_PUBLIC` — set to `1` only when a non-localhost bind is required
- `AGENTBOARD_GROK`, `AGENTBOARD_AGY`, `AGENTBOARD_MUSE`, `AGENTBOARD_PI` — CLI paths

## Tests

```bash
make test
```

Review screenshots manually before publication. Check for account names, hostnames, quota figures and desktop indicators.
