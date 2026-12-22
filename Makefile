# Single definition of the quality gate; CI only calls these targets.
CARGO ?= cargo

.PHONY: verify fmt fmt-check lint test build supply-chain-check

verify: fmt-check lint test build

fmt:
	$(CARGO) fmt --all

fmt-check:
	$(CARGO) fmt --all -- --check

lint:
	$(CARGO) clippy --locked --all-targets --all-features -- -D warnings

test:
	$(CARGO) test --locked --all-targets --all-features

build:
	$(CARGO) build --locked --release

# Needs cargo-deny and network access to the advisory database.
supply-chain-check:
	$(CARGO) deny --config deny.toml check advisories sources
