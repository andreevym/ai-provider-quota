.PHONY: install up down serve test privacy install-privacy-hook

PRIVACY_BASE ?= origin/main

export UID := $(shell id -u)
export GID := $(shell id -g)

install:
	./scripts/select-harnesses.sh
	docker compose up --build -d

up:
	./scripts/select-harnesses.sh --auto
	docker compose up --build -d

down:
	docker compose down

serve:
	cargo build --release --manifest-path backend/Cargo.toml
	./backend/target/release/agentboard serve

install-privacy-hook:
	@set -eu; \
	hook=$$(git rev-parse --git-path hooks/pre-push); \
	if git config --get core.hooksPath >/dev/null; then \
		echo 'Custom hooks directory detected. Integrate scripts/pre-push manually.' >&2; exit 1; \
	fi; \
	mkdir -p "$$(dirname "$$hook")"; \
	if test -e "$$hook" || test -L "$$hook"; then \
		cmp -s scripts/pre-push "$$hook" && test -x "$$hook" || \
			{ echo 'Existing pre-push hook left unchanged.' >&2; exit 1; }; \
	else \
		install -m 755 scripts/pre-push "$$hook"; \
	fi

privacy:
	python3 tests/privacy-test.py
	python3 scripts/check-privacy.py "$(PRIVACY_BASE)" HEAD

test:
	cargo check --locked --manifest-path backend/Cargo.toml
	cargo test --locked --manifest-path backend/Cargo.toml
	node --check extension.js
	node --check prefs.js
	node --check quota.js
	node --check zai.js
	node --check zai-sync.js
	gjs -m tests/zai-test.js
	gjs -m tests/quota-test.js
	sh tests/install-test.sh

.PHONY: install-zai
install-zai:
	test -f $(HOME)/.local/share/gnome-shell/extensions/codex-offline@local/metadata.json
	install -m 644 prefs.js quota.js zai.js zai-sync.js $(HOME)/.local/share/gnome-shell/extensions/codex-offline@local/
	install -Dm644 -t $(HOME)/.config/systemd/user agentboard-zai.service agentboard-zai.timer
	systemctl --user daemon-reload
	systemctl --user enable --now agentboard-zai.timer
