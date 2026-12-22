---
name: testing-laravel-rust-apps
description: Use when adding or changing Laravel Rust tests for MCP tool contracts, SQLite data, or PhilGEPS requests.
---

# Testing Laravel for Rust Applications

Locate `testing.md` and `http-client.md` with `node .agents/skills/writing-laravel-rust-apps/scripts/docs-path.mjs`.

## MCP behavior

- Follow the `#[laravel::test]` cases in `tests/mcp.rs`. Use the in-process client to exercise discovery and calls, not just handler functions.
- Check tool annotations, structured output, invalid inputs, and errors. Distinguish empty results from unavailable tables or upstream failures.
- Test the real SQLite query behavior using `src/testing.rs` and `db::migrate().await?` where a schema is needed. Keep tests for unavailable tables unmigrated. Never use a developer's cache.
- Cover the boundaries that matter for the change, such as leading-zero references, two suppliers on one award, null amounts, or totals unaffected by result limits.

## Outbound HTTP

Create a Laravel `client::fake()` before calling a live tool and keep its guard in a named variable until assertions finish. Use `client::sequence()` for retries and pagination. Check the recorded requests, form state, request count, and coverage warnings. Automated tests must not contact PhilGEPS.

## Verification

Run `cargo test --locked --test mcp` for tool changes, `cargo test --locked --test procurement` for models and migrations, then `cargo test --locked` for the full Rust suite.
