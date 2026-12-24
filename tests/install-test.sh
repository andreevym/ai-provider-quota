#!/bin/sh
# Regression checks for the Docker install that must show a local Grok quota.
set -eu

ROOT=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
cd "$ROOT"

fail() {
  echo "install-test: $*" >&2
  exit 1
}

grep -q 'ENTRYPOINT \["/entrypoint.sh"\]' Dockerfile || fail "Dockerfile must start through the entrypoint"
grep -q 'AGENTBOARD_GROK: /host/.grok/bin/grok' docker-compose.yml || fail "Compose must point at the mounted Grok binary"
grep -q 'AGENTBOARD_UID:' docker-compose.yml || fail "Compose must pass the host user id"
grep -q 'chown "$uid:$gid" /data' docker/entrypoint.sh || fail "entrypoint must make /data writable"
grep -q 'setpriv --reuid="$uid" --regid="$gid"' docker/entrypoint.sh || fail "entrypoint must drop to the host user"
grep -q 'stat -c %u' docker/entrypoint.sh || fail "entrypoint must use the owner of mounted host folders"
grep -q 'Grok|\$HOME/.grok|/host/.grok|rw' scripts/select-harnesses.sh || fail "Grok data must be mounted read-write"
grep -q 'Codex|\$HOME/.codex|/host/.codex|ro' scripts/select-harnesses.sh || fail "other harness folders must stay read-only"

OVERRIDE=$ROOT/docker-compose.override.yml
BACKUP=""
if [ -f "$OVERRIDE" ]; then
  BACKUP=$(mktemp)
  cp "$OVERRIDE" "$BACKUP"
fi

restore() {
  if [ -n "$BACKUP" ]; then
    cp "$BACKUP" "$OVERRIDE"
    rm -f "$BACKUP"
  else
    rm -f "$OVERRIDE"
  fi
}
trap restore EXIT

FAKE=$(mktemp -d)
mkdir -p "$FAKE/.codex" "$FAKE/.grok"
HOME="$FAKE" ./scripts/select-harnesses.sh --auto >/dev/null

grep -q "$FAKE/.codex:/host/.codex:ro" "$OVERRIDE" || fail "existing Codex folder must be mounted read-only"
grep -q "$FAKE/.grok:/host/.grok:rw" "$OVERRIDE" || fail "existing Grok folder must be mounted read-write"
if grep -q "$FAKE/.zcode" "$OVERRIDE"; then
  fail "missing harness folder must be skipped"
fi

HOME="$FAKE" docker compose -f docker-compose.yml -f "$OVERRIDE" config >/dev/null \
  || fail "compose must start when only some harness folders exist"

rm -rf "$FAKE"
FAKE=$(mktemp -d)
HOME="$FAKE" ./scripts/select-harnesses.sh --auto >/dev/null
grep -q 'services: {}' "$OVERRIDE" || fail "no harness folders must still produce a valid override"
HOME="$FAKE" docker compose -f docker-compose.yml -f "$OVERRIDE" config >/dev/null \
  || fail "compose must start when no harness folder exists"
rm -rf "$FAKE"

grep -q 'read-write because the allowlisted' SECURITY.md || fail "SECURITY.md must say Grok is mounted read-write"
grep -q 'Codex, ZCode, Antigravity, Claude, and Cursor are mounted read-only' SECURITY.md || fail "SECURITY.md must say the other harness folders are read-only"
if grep -q 'including `~/.claude` and `~/.cursor`' SECURITY.md && grep -q 'read-only, including' SECURITY.md; then
  fail "SECURITY.md must not say every harness folder is read-only"
fi
grep -q 'Unused prototype' collector.py || fail "collector.py must stay marked as an unused prototype"
if grep -r --exclude-dir=target -n 'collector[.]py' Makefile Dockerfile backend extension.js prefs.js quota.js zai.js zai-sync.js >/dev/null; then
  fail "collector.py must not be called by the product"
fi
grep -q 'make up' README.md || fail "README must name the non-interactive Docker start"
grep -q '/api/board' README.md || fail "README must name the board URL the page reads"
grep -q 'AI Provider Quota' AGENTS.md || fail "AGENTS.md must use the public product name"

echo "install tests ok"
