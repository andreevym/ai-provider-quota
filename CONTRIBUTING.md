# Contributing

AI Provider Quota is open to contributors. The collector command is still `agentboard`. Issues and pull requests are welcome.

The useful way to contribute here is through an AI coding agent: Codex, Claude Code, Cursor, Copilot, Grok, or another tool that can follow repository instructions.

## Who does what

- A person describes the goal, reviews the result, and decides what is merged.
- An AI coding agent reads [AGENTS.md](AGENTS.md) and writes the code.
- A pull request is accepted when the behavior, tests, and privacy rules hold.

People do not need to write the patch by hand. They do need to say what should change and check the result.

## Start here

1. Open an issue with the goal and the expected behavior.
2. Point an AI coding agent at this repository and ask it to follow `AGENTS.md`.
3. Run `make test`.
4. Open a pull request that says the code was written by AI and lists the commands the agent ran.

Good first changes: clearer docs, a failing test, a display bug in the web page or GNOME panel, or detection of an already supported local harness that does not require reading a token.

A new display client reads the same JSON. See [docs/architecture.md](docs/architecture.md).

## Security rules for every change

The Rust backend must never use provider tokens or call provider APIs. No component may open credential files.

The backend may start only these commands:

- `grok usage --json`
- `agy usage --json`
- `muse usage --json`
- `pi usage --format json`

Codex quota comes from local `rollout-*.jsonl` files. No Codex subprocess is started.

The only exception outside the backend is the [optional Z.ai GNOME helper](SECURITY.md#optional-zai-helper). GLM quota has no verified local usage source. Keep key access, the scoped OpenCode command and HTTPS requests within the documented limits. Test with synthetic fixtures only. Other provider commands and API calls are prohibited.

Claude and Cursor currently show agent counts with empty remaining quota. Do not fill that quota from tokens, credential files, or a provider API. Do not copy collectors named in [ACKNOWLEDGMENTS.md](ACKNOWLEDGMENTS.md).

`collector.py` is an unused prototype. Do not run it or extend it. The product collector is `agentboard`.

## Review

Maintainers review behavior, tests, the backend allowlist and compliance with the privacy rules in [SECURITY.md](SECURITY.md).

## Commit messages

Use Conventional Commits for non-merge commits. Start with a lowercase type,
an optional scope and a short description, for example `fix(gnome): handle missing quota`.
The pull request workflow checks each new commit subject.

## Before pushing

Run `make install-privacy-hook` once per clone. The local hook checks the
history of each pushed tip before Git sends objects, including force pushes.
It checks destination branch and tag names, annotated tag messages and tagger
identities. Use the same anonymous identity for tags as for commits.
It skips deletions and blocks pushes if the check fails. The installer leaves
existing custom hooks alone. If you maintain your own hook, integrate
`scripts/pre-push` and pass it the original pre-push input.

Run `make privacy` to check outgoing commits against `origin/main`. For another
base, use `make privacy PRIVACY_BASE=upstream/main`. To include the entire
history, use `make privacy PRIVACY_BASE=--root`. Set both author and committer
to `Anonymous` with `anonymous@example.invalid` for anonymous commits.
GitHub noreply addresses are accepted but can identify the account. The
checker also recognizes GitHub and supported bot identities. Review
screenshots and other binary files manually.

GitHub Actions checks the pull request range and the full history reachable
from each pushed revision. These checks run after upload. Run the local
check before pushing to avoid publishing private data.
