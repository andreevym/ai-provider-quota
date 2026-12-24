"""Unused prototype. The product collector is the Rust binary agentboard.

Do not run or extend this file. Codex quota in the product comes from
backend/src/codex.rs.

Read only local Codex token_count snapshots, without invoking the CLI.
"""
import json
import os
import time
from datetime import datetime
from pathlib import Path


def recent(root):
    if root.is_symlink():
        return []
    days = sorted(root.glob('[0-9]' * 4 + '/[0-9][0-9]/[0-9][0-9]'), reverse=True)
    files = []
    for day in days[:14]:
        if any(p.is_symlink() for p in (day, day.parent, day.parent.parent)):
            continue
        for path in day.glob('rollout-*.jsonl'):
            try:
                if not path.is_symlink() and path.is_file():
                    files.append((path.stat().st_mtime, path))
            except OSError:
                continue
    return sorted(files, reverse=True)[:12]


def snapshot(path):
    with path.open('rb') as stream:
        stream.seek(max(0, os.fstat(stream.fileno()).st_size - 2097152))
        lines = stream.read(2097152).splitlines()
    for line in reversed(lines):
        if b'"rate_limits"' not in line or b'"token_count"' not in line:
            continue
        try:
            event = json.loads(line)
            payload = event['payload']
            limits = payload['rate_limits']
            if event['type'] != 'event_msg' or payload['type'] != 'token_count':
                continue
            if not isinstance(limits, dict) or limits.get('limit_id') not in (None, 'codex'):
                continue
            stamp = int(datetime.fromisoformat(event['timestamp']).timestamp())
            windows = []
            for key in ('primary', 'secondary'):
                row = limits.get(key)
                if not isinstance(row, dict):
                    continue
                used, reset = row.get('used_percent'), row.get('resets_at')
                minutes = row.get('window_minutes')
                if not isinstance(used, (int, float)) or isinstance(used, bool) or not 0 <= used <= 100:
                    continue
                if type(reset) is not int or type(minutes) is not int or minutes <= 0:
                    continue
                label = {300: 'Session', 10080: 'Weekly'}.get(minutes, f'{minutes} min')
                windows.append(dict(label=label, remaining=round(100-used, 3), resetsAt=reset))
            if windows:
                return stamp, windows
        except (ValueError, KeyError, TypeError, OverflowError, OSError, RecursionError):
            continue
    return 0, []


def collect(root):
    latest, windows = 0, []
    for modified, path in recent(root):
        if latest and modified < latest - 2:
            break
        try:
            stamp, rows = snapshot(path)
            if stamp > latest:
                latest, windows = stamp, rows
        except OSError:
            continue
    stale = bool(latest and time.time() - latest > 900)
    provider = dict(id='codex', name='Codex', windows=windows, fetchedAt=latest,
                    stale=stale, status='ok' if windows else 'empty',
                    message='' if windows else 'No quota in recent Codex sessions')
    return dict(updatedAt=latest, providers=[provider])


if __name__ == '__main__':
    home = Path(os.environ.get('CODEX_HOME') or Path.home()/'.codex')
    print(json.dumps(collect(home/'sessions'), allow_nan=False))
