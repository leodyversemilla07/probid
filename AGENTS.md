# Laravel for Rust Application

See [README.md](README.md#developing-probid) for project context, architecture, and cache safeguards.

## Project Layout

- `src/main.rs`, `src/app.rs` — MCP startup and Laravel application configuration.
- `src/routes/mcp.rs` — Tool registration and application scopes.
- `src/mcp/` — Typed inputs, outputs, and tool logic.
- `src/services/` — External data sources and parsing.
- `src/models/`, `src/config/` — Database models and configuration.
- `database/migrations/` — Forward-only migrations.
- `tests/` — MCP and database integration tests.

## Commands

- Build: `cargo build --locked`
- Test: `cargo test --locked` or `cargo test --locked --test mcp`
- Lint: `cargo clippy --locked --all-targets -- -D warnings`
- Format: `cargo fmt` or `cargo fmt --check`
- List Laravel commands: `laravel list` or `cargo run --locked -- list`

## Conventions

- Check the installed framework docs before changing Laravel APIs. Follow sibling modules and keep handlers focused.
- Reserve stdout for MCP messages. Send diagnostics to stderr.
- Test observable behavior with an MCP client, isolated SQLite data, and Laravel HTTP fakes.

## Skills

Load the relevant `SKILL.md` under `.agents/skills/`:

- `writing-laravel-rust-apps` — Version-matched docs, application structure, and MCP handlers.
- `database-and-models` — Typed queries, SQLite keys, and migrations.
- `testing-laravel-rust-apps` — MCP tests, database fixtures, and HTTP fakes.
- `upgrading-laravel-rust` — Framework upgrades and compatibility checks.
