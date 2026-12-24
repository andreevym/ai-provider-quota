#!/usr/bin/env python3
"""Check commit identities and added text in BASE..HEAD without printing matches."""

import hashlib
import ipaddress
import re
import subprocess
import sys


NOREPLY = re.compile(r"[\w.+\[\]-]+@users\.noreply\.github\.com", re.I)
EMAIL = re.compile(r"(?<![\w.+-])[\w.+%-]+@[\w.-]+\.[a-z]{2,}\b", re.I)
HOME = re.compile(r"(?:/(?:home|Users)/|[A-Z]:[\\/]+Users[\\/]+)[\w.-]+", re.I)
IP = re.compile(r"(?<![\w.])(?:(?:\d{1,3}\.){3}\d{1,3}(?![\w.])|(?:f[cd][0-9a-f]{2}|fe[89ab][0-9a-f]):[a-f0-9:]+)(?:/\d{1,3}\b)?", re.I)
PRIVATE = tuple(map(ipaddress.ip_network, (
    "10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16", "169.254.0.0/16",
    "fc00::/7", "fe80::/10",
)))
SECRET = re.compile(
    r"-----BEGIN (?:[A-Z0-9 ]+ )?PRIVATE KEY-----|"
    r"\b(?:gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{24,}|"
    r"(?:AKIA|ASIA)[A-Z0-9]{16}|sk-[A-Za-z0-9_-]{20,}|"
    r"xox[baprs]-[\w-]{10,}|eyJ[\w-]{8,}\.[\w-]{8,}\.[\w-]{8,})"
)
ASSIGNMENT = re.compile(
    r"""(?ix)(?:\b(?:api[_-]?key|password|client[_-]?secret)["']?\s*[:=]\s*["']|
        \bBearer\s+)([a-z0-9_./+=-]{8,})"""
)
TOKEN_ASSIGNMENT = re.compile(
    r"""\b(?:access[_-]?)?token["']?\s*(?::=|:(?!:|\s*str\s*[,)=])|=(?!=|>))\s*""", re.I
)
TOKEN_VALUE = re.compile(r"""(?:(["'`])((?:\\.|(?!\1)[^\\])*)\1|((?!["'`])[^\s,;]+))""")
TOKEN_REFERENCE = re.compile(
    r"""(?:None|null|[a-zA-Z_]\w*_token\b|response\.json\(\)(?:\[["']\w+["']\])?"""
    r"""|os\.getenv\(\s*["']\w+["']\s*(?:,\s*None\s*)?\)"""
    r"""|process\.env(?:\.\w+|\[["']\w+["']\])|\$\w+|\$\{\w+\})\s*"""
)
FALLBACK = re.compile(r"(?:\|\||\?\?|\bor\b)\s*")
CONTINUATION = re.compile(r"(?:[:=]|\|\||\?\?|\bor\b)\s*$")
EXAMPLES = {"synthetic", "example", "placeholder", "redacted", "changeme"}
HUNK = re.compile(r"^@@ -\d+(?:,\d+)? \+(\d+)(?:,\d+)? @@")


def public_identity(address):
    return address.lower() in {
        "anonymous@example.invalid", "noreply@github.com", "dependabot@github.com",
    } or NOREPLY.fullmatch(address)


def approved_commit_email(address):
    # The maintainer opted in for Git author and committer fields only.
    digest = hashlib.sha256(address.encode()).hexdigest()
    return public_identity(address) or digest == "a6c8bee0ea2b51595924002dd0718a0b0c36877dd43914237b8d84f1c97d9210"


def public_name(name, address):
    if name == "Anonymous":
        return True
    if name == "GitHub":
        return address == "noreply@github.com"
    if name in {"dependabot[bot]", "github-actions[bot]"}:
        return address.split("+")[-1] == name + "@users.noreply.github.com"
    return name == "dependabot" and address == "dependabot@github.com"


def private_ip(value):
    try:
        address = ipaddress.ip_interface(value).ip
    except ValueError:
        return False
    return any(address.version == network.version and address in network and value != str(network)
               for network in PRIVATE)


def token_value_is_sensitive(line, pos):
    # A safe reference may still have a literal fallback.
    while ref := TOKEN_REFERENCE.match(line, pos):
        fallback = FALLBACK.match(line, ref.end())
        if not fallback:
            return ref.end() != len(line) and not line.startswith(
                (";", ",", "}", ")", "]", "#", "//"), ref.end()
            )
        pos = fallback.end()
    literal = TOKEN_VALUE.match(line, pos)
    if not literal:
        return False
    value = literal[2] or literal[3]
    return bool(value) and value.lower() not in EXAMPLES


def has_token_literal(line):
    return any(token_value_is_sensitive(line, m.end()) for m in TOKEN_ASSIGNMENT.finditer(line))


def findings(line):
    if any(not public_identity(addr) and addr.lower().split("@")[1] not in {
        "example.com", "example.net", "example.org", "example.invalid"
    } for addr in EMAIL.findall(line)):
        yield "email"
    if HOME.search(line):
        yield "home path"
    if any(private_ip(value) for value in IP.findall(line)):
        yield "private IP"
    if SECRET.search(line) or has_token_literal(line) or any(
        v.lower() not in EXAMPLES for v in ASSIGNMENT.findall(line)
    ):
        yield "possible secret"


def text_findings(lines):
    """Keep assignment context but report only expressions touching added lines."""
    pending = []
    first_added = None
    for number, line, added in lines:
        if pending and not (CONTINUATION.search(pending[-1]) or FALLBACK.match(line.lstrip())):
            pending.clear()
            first_added = None
        if added:
            for category in findings(line):
                yield number, category
        if not pending and not TOKEN_ASSIGNMENT.search(line):
            continue
        if not line.strip():
            continue
        if added and first_added is None:
            first_added = number
        pending.append(line.strip())
        if len(pending) > 1 and first_added is not None and not CONTINUATION.search(line):
            if has_token_literal(" ".join(pending)) and not has_token_literal(line):
                yield first_added, "possible secret"


def patch_hunks(patch):
    path, lineno, lines = None, None, []
    for line in patch.split("\n"):
        match = HUNK.match(line)
        if line.startswith("diff --git ") or match:
            if lines:
                yield path, lines
                lines = []
            if match:
                lineno = int(match[1])
            else:
                path, lineno = None, None
        elif lineno is None and line.startswith("+++ "):
            path = line[4:].removeprefix("b/").strip()
            if any(findings(path)) or not path.isprintable():
                path = "[redacted path]"
        elif lineno is not None and line.startswith(("+", " ")):
            lines.append((lineno, line[1:], line.startswith("+")))
            lineno += 1
    if lines:
        yield path, lines


def message_findings(message):
    return text_findings((n, line, True) for n, line in enumerate(message.splitlines(), 1))


def git(*args):
    return subprocess.check_output(
        ["git", "--no-pager", *args], stderr=subprocess.DEVNULL
    ).decode("utf-8", "replace")


def check_tags(oid):
    count = 0
    while git("cat-file", "-t", oid).strip() == "tag":
        header, _, message = git("cat-file", "tag", oid).partition("\n\n")
        fields = dict(line.split(" ", 1) for line in header.splitlines())
        tagger = re.fullmatch(r"(.*) <([^<>]+)> \d+ [+-]\d{4}", fields.get("tagger", ""))
        if not tagger or not public_name(tagger[1], tagger[2]) or not public_identity(tagger[2]):
            print(f"{oid[:12]} tagger identity")
            count += 1
        for label, text in (("tag name", fields["tag"]), ("tag message", message)):
            for _, category in message_findings(text):
                print(f"{oid[:12]} {label} {category}")
                count += 1
        oid = fields["object"]
    return count


def check(base, head, destination=None):
    count = check_tags(head)
    if destination:
        for category in findings(destination):
            print(f"destination ref {category}")
            count += 1
    head = git("rev-parse", "--verify", head + "^{commit}").strip()
    revision = f"{base}..{head}" if base else head
    records = git("log", "-z", "--format=%H%x00%an%x00%ae%x00%cn%x00%ce%x00%B", revision)
    fields = records.removesuffix("\0").split("\0") if records else []
    for offset in range(0, len(fields), 6):
        sha, author, ae, committer, ce, message = fields[offset:offset + 6]
        for label, name, address in (("author", author, ae), ("committer", committer, ce)):
            if not public_name(name, address):
                print(f"{sha[:12]} {label} name")
                count += 1
            if not approved_commit_email(address):
                print(f"{sha[:12]} {label} email")
                count += 1
        for number, category in message_findings(message):
            print(f"{sha[:12]} commit message:{number} {category}")
            count += 1
        diff = ("diff-tree", "--root", "--diff-merges=first-parent", "--no-commit-id",
                "--no-renames", "--no-ext-diff", "--no-textconv", "--no-color")
        # Patch headers omit empty and binary files and may quote unusual names.
        paths = git(*diff, "-r", "--name-only", "-z", "--diff-filter=AMT", sha)
        for filename in paths.split("\0"):
            for category in findings(filename):
                print(f"{sha[:12]} file path {category}")
                count += 1
        for path, lines in patch_hunks(git(*diff, "-p", "-U8", sha)):
            for lineno, category in text_findings(lines):
                print(f"{sha[:12]} {path}:{lineno} {category}")
                count += 1
    print(f"Checked {len(fields) // 6} commits, {count} findings.")
    return int(bool(count))


def main():
    if len(sys.argv) not in (3, 4):
        print("Usage: check-privacy.py BASE|--root HEAD [DESTINATION_REF]", file=sys.stderr)
        return 2
    try:
        def resolve(ref, kind):
            return git("rev-parse", "--verify", "--end-of-options", ref + "^{" + kind + "}").strip()

        base = None if sys.argv[1] == "--root" else resolve(sys.argv[1], "commit")
        head = resolve(sys.argv[2], "object")
        return check(base, head, *sys.argv[3:])
    except (OSError, subprocess.CalledProcessError, KeyError, ValueError):
        print("Unable to read the requested Git history.", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
