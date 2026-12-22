---
name: writing-laravel-rust-apps
description: Use when adding or changing Laravel Rust application code, MCP tools, configuration, or outbound HTTP services.
---

# Writing Laravel for Rust Applications

## Consult the installed framework docs

Locate the guides for the version selected by Cargo:

```sh
node .agents/skills/writing-laravel-rust-apps/scripts/docs-path.mjs
```

Start with `documentation.md`. Check `lifecycle.md`, `context.md`, and `configuration.md` for application boot and scopes, or `http-client.md` for outbound requests. For MCP APIs, check the installed `rmcp` crate and existing tools.

## Add or change a tool

1. Check the public contract in `README.md` and the closest handler in `src/routes/mcp.rs`. Preserve existing tool names and input shapes unless a change is requested.
2. Define typed inputs and outputs in `src/mcp/`. Use Serde and JSON Schema. Enforce limits and required values in code before sending requests or querying the database.
3. Keep the route thin. Run framework-dependent work in a Laravel application scope. Keep HTTP sessions, retries, and parsing in the source service.
4. Return structured data. Distinguish missing data and partial coverage from an empty result. Keep stdout free of diagnostics.
5. Verify the behavior through the MCP client in `tests/mcp.rs`. Update the tool examples in `README.md` when the contract changes.

## Rust conventions

- Follow neighboring modules. Prefer concrete types, direct queries, and early returns over speculative wrappers.
- Read environment settings through `src/config/`. Check `Cargo.toml` before relying on optional drivers.
- Use `laravel::now()` for record timestamps so tests can control time.
- Keep `[lib] name = "app"`; integration tests import `app::*`.
