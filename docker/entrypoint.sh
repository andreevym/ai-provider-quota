#!/bin/sh
# Start as root only long enough to make /data writable, then drop to the host user.
set -eu

uid="${AGENTBOARD_UID:-10001}"
gid="${AGENTBOARD_GID:-10001}"

# Compose defaults to 10001 when UID is not exported. Official CLIs need the
# owner of the mounted host folders, otherwise Grok reports that it is signed out.
if [ "$uid" = "10001" ] && [ "$gid" = "10001" ]; then
  for dir in /host/.grok /host/.codex /host/.zcode /host/.gemini/antigravity /host/.claude /host/.cursor; do
    if [ -d "$dir" ]; then
      owner_uid=$(stat -c %u "$dir")
      owner_gid=$(stat -c %g "$dir")
      if [ "$owner_uid" != "0" ]; then
        uid="$owner_uid"
        gid="$owner_gid"
      fi
      break
    fi
  done
fi

if [ "$(id -u)" = "0" ]; then
  mkdir -p /data
  chown "$uid:$gid" /data
  exec setpriv --reuid="$uid" --regid="$gid" --clear-groups --inh-caps=-all -- "$@"
fi

exec "$@"
