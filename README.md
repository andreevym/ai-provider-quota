# AI Provider Quota

AI Provider Quota shows Codex quota and AI quota for installed coding tools. Claude Code usage is limited to the provider card and agent count; remaining quota stays empty. Cursor also shows agent counts with empty quota. Missing quota is never invented. The optional GLM helper uses OpenCode or a dedicated key in GNOME Keyring.

The GitHub project is AI Provider Quota. The collector command is still `agentboard`. The web page and the GNOME panel only display JSON from the backend. The page reads `http://127.0.0.1:38741/api/board`.

AI Provider Quota показывает квоту Codex и AI quota установленных инструментов. Claude Code usage сейчас ограничен карточкой и числом агентов; оставшаяся квота пустая. У Cursor видны агенты, квота пустая. Пустая квота не заполняется выдуманными числами. Для GLM можно добавить ключ Z.ai в настройках Agents.

![Agents in the GNOME panel showing Codex, Grok and GLM Team quotas and local agent counts](docs/screenshots/agents-gnome.png)

The GLM card shows the remaining five-hour and weekly quotas for one Team seat. The top bar shows the lower of the two percentages.

## What is shown now

A tool appears only when it is installed.

| Tool | Agent count | Quota now |
| --- | --- | --- |
| Codex | yes | Codex quota from local session logs |
| Grok | yes | `grok usage --json` |
| Antigravity | yes | `agy usage --json` |
| Muse | yes | `muse usage --json` |
| Pi | yes | `pi usage --format json` |
| Claude Code | yes | empty |
| ZCode / GLM | yes | optional Z.ai Coding Plan |
| Cursor Agent | yes | empty |
| OpenCode, Cline, Continue, DeepSeek | yes | no provider quota card |

Grok, Antigravity, Muse, and Pi quota appear only when that tool is installed, connected, and the allowlisted usage command returns data. If a quota source is missing, the value stays empty.

A harness is a local tool. It shows agent and subagent counts. A provider is a quota card. ZCode maps to GLM. Claude Code maps to Claude. Cursor Agent maps to Cursor. OpenCode, Cline, Continue, and DeepSeek have harness counts only.

## Empty quota

| What you see | What it means |
| --- | --- |
| No card | The tool was not found on this computer, or Docker did not see its folder or binary |
| `Quota not connected` and Connect | The provider was found. The local flag is off. Codex starts connected. The others start disconnected |
| Connect is on, and the card says `No quota data` | The flag is on, and no local quota arrived. Claude and Cursor stay in this state |
| Codex says `Last known quota` | The number came from local session logs older than 15 minutes |
| `—` | There is no number. The app does not fill one in |

## Not supported yet

Kimi and Alibaba are not supported. They can be added later only after a local binary or non-secret data directory is identified. Quota can be added only after a privacy-safe local source or allowlisted usage command is verified. Tokens, credential files, and provider HTTP APIs stay out of scope.

Claude Code and Cursor quota can be added the same way: only from local non-secret files or an official usage command that a person adds to the allowlist. There is no such source for them now.

## Install

Need Git, Make, Docker, and Docker Compose. Start Docker first.

```bash
git --version
make --version
docker compose version
```

Copy the repository URL and replace `REPOSITORY_URL` below with it.

```bash
git clone REPOSITORY_URL ai-provider-quota
cd ai-provider-quota
make up
```

`make up` mounts every harness folder it finds and starts Docker. A missing folder is skipped. `make install` asks which found folders to mount.

Open http://127.0.0.1:38741/.

Check http://127.0.0.1:38741/health. The reply should be `{"ok":true}`.

Stop with `make down`.

### Optional GLM quota on GNOME

With ZCode installed and mounted, run `make install-zai` after installing the GNOME extension and updating the backend. In Agents preferences open **GLM · Z.ai Coding Plan**, choose **Use Z.AI Coding Plan from OpenCode** for automatic lookup, or enter a separate key and select **Save key and connect GLM**. This targets the local default backend on port 38741. To revoke access select **Disconnect GLM and delete manual key**. Disconnect on the web page pauses polling but keeps the key.

If the personal endpoint returns code 500 without limits, the helper checks for one active Team project. It skips ambiguous memberships. [Team usage](https://z.ai/manage-apikey/coding-plan/team/usage-stats) is available in the Z.ai console. The panel shows the remaining five-hour and weekly plan allowances when reported by Z.ai. These are subscription limits, not per-key token totals. Missing or expired windows stay empty. Check `systemctl --user status agentboard-zai.service` for sync failures.

The first source on the page is this computer. Codex is connected by default. Other providers show Connect. Connect writes a local flag. It does not log in to the provider and does not read a token. After Connect, Grok quota appears only when Grok is installed and `grok usage --json` returns data. In Docker, Antigravity, Muse, and Pi quota appear only when that binary is available to the container.

You can add another Agentboard source after Check succeeds. A source that does not answer stays empty. Connect on this page changes only the first local source.

Docker and a host `agentboard serve` use the same port and keep separate connection files.

The GNOME panel is optional and is not installed by `make up`. Manual steps for GNOME Shell 49 are in [docs/development.md](docs/development.md).

## Architecture

`agentboard` collects the data. The web page, the GNOME panel, and `agentboard status` only display JSON. See [docs/architecture.md](docs/architecture.md).

## Privacy

The Docker backend does not read provider tokens, does not open credential files, and does not call provider HTTP APIs. See [SECURITY.md](SECURITY.md).

## Русский

Нужны Git, Make, Docker и Docker Compose. Сначала запусти Docker.

Скопируй URL репозитория и подставь его вместо `REPOSITORY_URL`.

```bash
git clone REPOSITORY_URL ai-provider-quota
cd ai-provider-quota
make up
```

`make up` монтирует найденные папки и поднимает Docker. Нет папки — строка пропускается. `make install` спрашивает, какие найденные папки монтировать.

Открой http://127.0.0.1:38741/. Проверка: http://127.0.0.1:38741/health должен вернуть `{"ok":true}`. Остановить: `make down`.

Первый источник на странице — этот компьютер. Codex подключён сразу. У остальных есть Connect. Connect пишет локальный флаг. Это не вход в аккаунт и не чтение токена. Квота Grok после Connect появляется только если Grok установлен и `grok usage --json` вернул данные.

Пустая квота остаётся пустой. У Claude Code и Cursor видны агенты, оставшаяся квота пустая. Kimi и Alibaba пока не поддерживаются.

Панель GNOME в эту установку не входит. Ручные шаги для GNOME Shell 49 есть в [docs/development.md](docs/development.md).

## Contribute

Contributions through AI coding agents are welcome. Start with [CONTRIBUTING.md](CONTRIBUTING.md). Agents should read [AGENTS.md](AGENTS.md).

Проект открыт для контрибьюторов. Код пишут ИИ-агенты. Человек ставит задачу и проверяет результат.
