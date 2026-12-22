.PHONY: build release test test-mcp lint fmt check ci

build:
	cargo build --locked

release:
	cargo build --release --locked --bin probid

test:
	cargo test --locked

test-mcp:
	cargo test --locked --test mcp

lint:
	cargo clippy --locked --all-targets -- -D warnings

fmt:
	cargo fmt

check:
	cargo fmt --check
	cargo clippy --locked --all-targets -- -D warnings

ci: check test
	@echo "All CI checks passed."
