# Architecture

AI Provider Quota separates collection from display. The collector command is `agentboard`.

## Who collects

The Rust binary `agentboard` collects local snapshots. It reads local non-secret files and, when a provider is connected, may run an allowlisted usage command. It serves JSON on `http://127.0.0.1:38741`.

The optional GNOME helper `zai-sync.js` runs outside Docker. It uses a manual key from GNOME Keyring or the active Z.AI Coding Plan credential from OpenCode to fetch personal or Team quota. The GNOME preferences window can save or delete the manual key. See [Z.ai helper security](../SECURITY.md#optional-zai-helper).

The backend reads only the resulting quota snapshot from the read-only ZCode mount. Its privacy flags describe the backend. The helper keeps keys and Team identifiers out of that snapshot and the API.

Current display clients:

- the web page in `web/index.html`, compiled into the binary
- the GNOME panel in `extension.js`
- `agentboard status`, which prints the local snapshot

A new display client for another platform reads the same JSON.

## Local snapshot

`GET /api/status` and `GET /status` return the local snapshot. `agentboard status` prints the same object.

The server accepts `Host` only as `127.0.0.1`, `localhost`, or `::1`. Any other host gets `403` and `{"error":"host not allowed"}`.

Root fields:

| Field | Meaning |
| --- | --- |
| `updatedAt` | Unix seconds of the newest provider fetch, or `0` |
| `privacy.readsTokens` | always `false` |
| `privacy.usesUserToken` | always `false` |
| `privacy.message` | privacy sentence |
| `allowlist` | installed allowlisted commands |
| `harnesses` | installed harnesses only |
| `providers` | providers of installed harnesses only |
| `agents.running` | sum of harness agent counts |
| `agents.subagents` | sum of harness subagent counts |

A harness has `id`, `name`, `providerId`, `agents`, and `subagents`. `providerId` is `null` for OpenCode, Cline, Continue, and DeepSeek. ZCode maps to `glm`.

A provider has `id`, `name`, `windows`, `fetchedAt`, `stale`, `status`, `message`, `agents`, `subagents`, and `connected`. There is no provider-level `remaining`.

A window has `label`, `remaining`, and `resetsAt`. Empty quota is an empty `windows` array.

Provider `status` values from the backend:

| `status` | When |
| --- | --- |
| `offline` | provider is not connected |
| `empty` | connected, and no local quota data |
| `ok` | quota windows are present |
| `stale` | Codex log is older than 900 seconds |

Nearby routes: `GET /health` returns `{"ok":true}`. `GET /` returns the web page. `GET /api/allowlist` and `GET /api/providers` describe the local collector.

## Board and sources

The web page and the GNOME panel read `GET /api/board`.

The board starts from the local snapshot and adds `sources`. The first source is this computer. Extra sources are other Agentboard addresses saved after a successful check.

A check calls `GET /api/status` on that address. The reply must have `privacy.readsTokens` and `privacy.usesUserToken` set to `false`, and must include `providers` and `harnesses` arrays. Save stays unavailable until that check succeeds.

If a saved source does not answer, its status is `offline` and its quota and agent counts stay empty. If the reply is not Agentboard status, its status is `invalid` and the values stay empty.

Connect and disconnect are `POST /api/providers/<id>/connect` and `POST /api/providers/<id>/disconnect` with header `X-Agentboard: 1`. They change only the local flag. They do not log in to a provider. The web page offers those buttons on the first local source. The GNOME panel does not.

Source changes use `POST /api/sources/check`, `POST /api/sources`, `POST /api/sources/<id>/update`, and `POST /api/sources/<id>/remove`, also with `X-Agentboard: 1`.

## Rules for a new display client

A client must:

1. Read `GET /api/board`, or the local `GET /api/status` if it shows only this computer.
2. Show only the providers and harnesses that arrived in the JSON.
3. Leave quota empty when `windows` is empty.
4. Reject a snapshot whose `privacy.readsTokens` or `privacy.usesUserToken` is not `false`.
5. Treat `agentboard` as the only collector.

A client may ignore unknown fields and hide rows with local settings. It may send connect, disconnect, or source changes with `X-Agentboard: 1`.

A client must not keep its own allowlist, parse `rollout-*.jsonl`, or run `grok usage`.
