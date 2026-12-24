#!/usr/bin/env python3
"""Exercise the privacy checker in a temporary Git repository."""
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest


CHECK = Path(__file__).resolve().parents[1] / "scripts" / "check-privacy.py"
ANON = "anonymous@example.invalid"


class PrivacyCheck(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
        self.env.update(GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1",
                        GIT_AUTHOR_NAME="Anonymous", GIT_COMMITTER_NAME="Anonymous",
                        GIT_AUTHOR_EMAIL=ANON, GIT_COMMITTER_EMAIL=ANON)
        self.git("init", "-q")
        self.git("commit", "--allow-empty", "-qm", "base")
        self.base = self.git("rev-parse", "HEAD").strip()

    def git(self, *args):
        return subprocess.check_output(["git", *args], cwd=self.root, env=self.env, text=True)

    def commit(self, body):
        (self.root / "sample").write_text(body)
        self.git("add", "sample")
        self.git("commit", "-qm", "change")

    def check(self, base=None):
        return subprocess.run([sys.executable, CHECK, base or self.base, "HEAD"],
                              cwd=self.root, env=self.env, capture_output=True, text=True)

    def test_removed_leaks_and_distinct_identities(self):
        email = "fixture@" + "company.test"
        path = "/home/" + "fixture/private"
        ip = "192." + "168.3.8"
        key = "ghp_" + "Z" * 36
        self.env["GIT_AUTHOR_EMAIL"] = email
        self.env["GIT_COMMITTER_EMAIL"] = "second@" + "company.test"
        self.commit("\n".join((email, path, ip, key)) + "\n")
        self.env.update(GIT_AUTHOR_EMAIL=ANON, GIT_COMMITTER_EMAIL=ANON)
        self.commit("clean\n")
        result = self.check()
        self.assertEqual(result.returncode, 1)
        for label in ("author email", "committer email", "sample:1 email", "sample:2 home path",
                      "sample:3 private IP", "sample:4 possible secret"):
            self.assertIn(label, result.stdout)
        for value in (email, path, ip, key, "company.test"):
            self.assertNotIn(value, result.stdout + result.stderr)

    def test_public_identities_and_fixtures(self):
        self.env.update(GIT_AUTHOR_NAME="dependabot[bot]", GIT_COMMITTER_NAME="GitHub")
        self.env.update(GIT_AUTHOR_EMAIL="42+dependabot[bot]@users.noreply.github.com",
                        GIT_COMMITTER_EMAIL="noreply@github.com")
        self.commit("Example: demo@example.org, http://127.0.0.1:38741, "
                    "https://192.0.2.3/\nAuthorization: Bearer synthetic\n")
        result = self.check()
        self.assertEqual(result.returncode, 0, result.stdout)
        self.assertIn("0 findings", result.stdout)

    def test_names_with_anonymous_email(self):
        self.env.update(GIT_AUTHOR_NAME="Example Author", GIT_COMMITTER_NAME="Example Committer")
        self.commit("clean")
        result = self.check()
        self.assertEqual(result.returncode, 1)
        for role in ("author", "committer"):
            self.assertIn(role + " name", result.stdout)
        self.assertNotIn("Example", result.stdout + result.stderr)

    def test_email_in_paths_even_without_patch(self):
        email = "fixture@" + "company.test"
        for prefix, data in (("empty", b""), ("binary", b"\0"), ("text", b"clean")):
            (self.root / (prefix + "-" + email)).write_bytes(data)
        self.git("add", ".")
        self.git("commit", "-qm", "add fixtures")
        result = self.check()
        self.assertEqual(result.returncode, 1)
        self.assertEqual(result.stdout.count("file path email"), 3)
        self.assertNotIn(email, result.stdout + result.stderr)

    def test_generic_token_assignments(self):
        value = "synthetic_" + "Z" * 24
        name = "token"
        self.commit(f'{name} = "{value}"\n{name.upper()}={value}\n{{"{name}": "{value}"}}\n'
                    'token = "synthetic"\nnotoken = "harmless"\n')
        result = self.check()
        self.assertEqual(result.returncode, 1)
        self.assertEqual(result.stdout.count("possible secret"), 3)
        self.assertNotIn(value, result.stdout + result.stderr)

    def test_short_and_punctuated_tokens(self):
        samples = ['"abc"', "'!a'", '"#abc!123"', '`@xyz`', '$a!b', '42', '"response.json()"']
        self.commit("\n".join("token" + op + value for value in samples for op in (" = ", " := ")))
        result = self.check()
        self.assertEqual(result.returncode, 1)
        self.assertEqual(result.stdout.count("possible secret"), 2 * len(samples))
        self.assertNotIn("#abc!123", result.stdout + result.stderr)

    def test_token_references(self):
        expressions = ['response.json()', 'process.env.API_KEY;', 'process.env["API_KEY"]', '""']
        self.commit("\n".join("token" + " = " + expr for expr in expressions))
        result = self.check()
        self.assertEqual(result.returncode, 0, result.stdout)

    def install_hook(self):
        scripts = self.root / "scripts"
        scripts.mkdir()
        shutil.copyfile(CHECK, scripts / CHECK.name)
        hook = self.root / ".git/hooks/pre-push"
        hook.parent.mkdir(exist_ok=True)
        shutil.copyfile(CHECK.with_name("pre-push"), hook)
        hook.chmod(0o755)
        self.git("init", "--bare", "-q", "remote.git")

    def assert_blocked(self, source, destination, category):
        result = subprocess.run(["git", "push", "-q", "remote.git", f"{source}:{destination}"],
                                cwd=self.root, env=self.env, capture_output=True, text=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("Push blocked", result.stderr)
        self.assertIn(category, result.stdout + result.stderr)
        self.assertFalse(self.git("ls-remote", "remote.git", destination))

    def test_tag_identity_message_and_destination(self):
        self.install_hook()
        self.git("tag", "-a", "clean", "-m", "release")
        self.git("push", "-q", "remote.git", "refs/tags/clean")
        email = "fixture@" + "company.test"
        self.assert_blocked("HEAD", "refs/heads/" + email, "destination ref email")
        self.assert_blocked("HEAD", "refs/tags/" + email, "destination ref email")
        self.git("tag", "-a", "message", "-m", "token" + " = '!abc'")
        self.assert_blocked("message", "refs/tags/message", "tag message possible secret")
        self.env.update(GIT_COMMITTER_NAME="Test Person", GIT_COMMITTER_EMAIL=email)
        self.git("tag", "-a", "private", "-m", "release")
        self.assert_blocked("private", "refs/tags/private", "tagger identity")

    def test_fallbacks_and_access_tokens(self):
        self.install_hook()
        for i, expr in enumerate(['process.env.API_KEY || "!a"', 'process.env.KEY??"abc"',
                                  'os.getenv("TOKEN") or "abc"', '"!x"']):
            name = "access_token" if i == 3 else "token"
            self.commit(name + ' = ' + expr)
            self.assert_blocked("HEAD", f"refs/heads/bad{i}", "possible secret")
            self.git("checkout", "-q", "--detach", self.base)

    def test_safe_values_can_be_pushed(self):
        self.install_hook()
        safe = ['os.getenv("TOKEN")', 'None', 'process.env.KEY || process.env.OTHER;',
                'existing_token', 'os.getenv("TOKEN", None)', 'response.json()["token"]',
                'process.env.KEY ||\n  process.env.OTHER;', '\n  response.json()["token"]']
        self.commit("\n".join("token" + " = " + expr for expr in safe) +
                    '\n{"token": null}\ndef load(token: str) -> None: pass\n')
        self.git("push", "-q", "remote.git", "HEAD:refs/heads/safe")

    def test_multiline_literals_block_push(self):
        self.install_hook()
        for i, prefix in enumerate(["", "process.env.KEY ||", "process.env.KEY\n  ??",
                                    'os.getenv("TOKEN") or']):
            self.commit("const token" + " = " + prefix + '\n  "!abc";')
            self.assert_blocked("HEAD", f"refs/heads/multiline{i}", "possible secret")
            self.git("checkout", "-q", "--detach", self.base)

    def test_multiline_context_in_incremental_diff(self):
        prefix = "const token" + " = process.env.KEY ||\n"
        self.commit(prefix + "  process.env.OTHER;\n")
        base = self.git("rev-parse", "HEAD").strip()
        self.commit(prefix + '  "!abc";\n')
        result = self.check(base)
        self.assertEqual(result.returncode, 1)
        self.assertIn("sample:2 possible secret", result.stdout)
        self.assertNotIn("!abc", result.stdout)
        base = self.git("rev-parse", "HEAD").strip()
        self.commit(prefix + '  "!abc";\n// unrelated change\n')
        self.assertEqual(self.check(base).returncode, 0)

    def test_pre_push_blocks_non_head_tip(self):
        self.install_hook()
        self.commit("token" + " = '!abc'")
        self.git("branch", "unsafe")
        self.git("checkout", "-q", "--detach", self.base)
        self.git("push", "-q", "remote.git", "HEAD:refs/heads/clean")
        result = subprocess.run(["git", "push", "-q", "remote.git", "unsafe"],
                                cwd=self.root, env=self.env, capture_output=True, text=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("Push blocked", result.stderr)
        self.assertNotIn("!abc", result.stdout + result.stderr)
        self.assertNotIn("unsafe", self.git("ls-remote", "remote.git"))
        self.git("push", "-q", "remote.git", ":refs/heads/clean")

    def test_root_and_commit_message(self):
        message = "api_key='" + "Z" * 24 + "'"
        path = "/Users/" + "fixture/old"
        (self.root / "sample").write_text(path + "\n")
        self.git("add", "sample")
        self.git("commit", "--amend", "-qm", message)
        self.commit("clean\n")
        result = self.check("--root")
        self.assertEqual(result.returncode, 1)
        self.assertIn("commit message:1 possible secret", result.stdout)
        self.assertIn("sample:1 home path", result.stdout)
        self.assertIn("Checked 2 commits", result.stdout)
        self.assertNotIn(message, result.stdout)
        self.assertNotIn(path, result.stdout)

    def test_invalid_revision(self):
        self.assertEqual(self.check("missing").returncode, 2)


if __name__ == "__main__":
    unittest.main()
