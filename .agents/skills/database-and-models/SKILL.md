---
name: database-and-models
description: Use when changing Laravel Rust models, SQLite queries, cache compatibility, or forward-only migrations.
---

# Database, Models & Migrations

Locate the installed guides with `node .agents/skills/writing-laravel-rust-apps/scripts/docs-path.mjs`. Check `models.md`, `queries.md`, `database.md`, `migrations.md`, and `schema.md` as needed.

## Models and queries

- Check the existing migrations and `src/models/` before choosing a key. Notice references are text, including leading zeros. For awards, use `db::FromRow` and filter by both reference and supplier; Laravel's single-key model cannot represent that identity.
- For single-key models, `#[model]` already derives `Clone`, `Debug`, and `Serialize`. Use typed columns and wrap nullable fields in `Option<T>`.
- Use `laravel::numeric::Decimal` for monetary values. Preserve the difference between missing values and stored zeros.
- Bind query parameters. Use literal substring filters for user text, deterministic ordering with tie-breakers, and bounded result sets. Compute profile aggregates before limiting recent records.

## Migrations

1. Generate a new migration with `laravel make:migration <name>`. Never edit a migration already applied to a shared database.
2. Use the schema builder in `migrate(tx: &mut Transaction<'_>)`. Laravel compiles migrations through `src/app.rs` and `build.rs`.
3. Follow the README to configure a separate writable SQLite database. Never migrate the Python cache or run migrations during MCP startup.
4. Run `cargo test --locked --test procurement` and check that a second migration run has no pending changes.
