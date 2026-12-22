# Rust MCP / Python reference parity check

Date: 2026-12-22

Scope: Compare the Rust MCP server at commit `250631e` with the unchanged Python reference implementation on one isolated SQLite fixture. The fixture had 13 notices and 19 awards, including triggers for R1–R6 plus unrelated road-procurement records.

## Method

1. Created an isolated SQLite database in `/tmp/opencode` using the Python cache schema and populated it with the combined detector fixture from `tests/mcp/probe.rs`.
2. Called the Python reference functions from `probid_probing_agent.core.data.cache` and `probid_probing_agent.core.analysis.detectors` against that database.
3. Built `target/debug/probid`, started it over stdio with `DATABASE_URL=sqlite://<fixture>?mode=ro`, and called MCP tools through JSON-RPC.
4. Compared scoped counts, findings, evidence values and lookup results. The fixture and script were temporary and are not committed.

## Results

| Area | Python reference | Rust MCP | Result |
| --- | --- | --- | --- |
| `get_data_status` | — | 13 notices, 19 awards | Counts match fixture |
| `search_notices` (`query=laptop`, `agency=DICT`, limit 100) | 10 references | 10 references | Same set |
| `search_awards` (`supplier=ACME`, limit 100) | 8 references | 8 references | Same set |
| `get_notice` (`N01`) | Ref, title, agency available | Same values | Match |
| `repeat` / `find_repeat_awardees` (`min_count=6`) | ACME CORP, 8 awards | ACME CORP, 8 distinct references | Match on fixture |
| `overprice` / `compare_category_budgets` (`category=laptop`) | IT Equipment, 10 samples | IT Equipment, 10 samples | Match on fixture |
| `network` / `get_supplier_network` (`ACME CORP`) | Agencies DICT and DepEd; peer NEAR CO with 2 shared agencies | Same 2 agencies; peer NEAR CO with 2 shared agencies plus evidence | Match |
| `probe_procurement` (`query=laptop`, `repeat_min_count=6`, `max_findings=10`) | 26 records, 10 notices, 16 awards, 2 agencies, 10,265,000 total | Same counts and total as decimal `10265000` | Match |
| Probe findings | R1, R3, R2, R4, R5, R6, R8 | R1, R3, R2, R4, R5, R6; R8 in `limitations` | Expected schema difference |
| R1–R5 trigger, severity and confidence | Same | Same | Match |
| R6 | Low severity, medium confidence | Low severity, low confidence | Expected difference |
| Data quality | `adequate` | `limited` | Expected rule difference |

The shared-fixture check confirms that the Rust MCP tools and Python reference reach the same core procurement facts and R1–R6 triggers on the same data. The report structures intentionally differ where the Rust server separates limitations, provides richer evidence and uses stricter denominators, as documented in the README migration notes section.

## Intentional differences verified

- Rust returns `scope` instead of `metadata`, uses `_php` monetary fields with decimal strings, omits `pages_scanned`, and does not add `generated_at`.
- R7 and R8 are limitations in Rust rather than findings or risk-map entries; R6 is always low confidence.
- Rust data quality is `limited` when awards are below 15 **or** notices are below 25; Python uses **and**.
- Rust requires single-award references for R2 and R3, checks missing agency rows for R6, and uses literal substring matching instead of SQL wildcards.
- `get_supplier_network` requires an exact supplier name and returns paired source evidence; the Python reference uses a substring lookup.

## Remaining reference-only surface

The following Python capabilities were not ported to the Rust MCP server: interactive agent harness, session persistence, AI provider integrations, TUI/REPL, and session export artifacts. The Python procurement CLI commands have Rust equivalents through MCP tools, law resources, and investigation prompts.

## Verification run

- Rust: `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked` (31 MCP tests, 2 procurement tests).
- Python reference: `uv run --no-sync ruff check packages/`, `uv run --no-sync ruff format --check packages/`, `uv run --no-sync ty check` passed with 3 existing type-check warnings in `packages/tui`.
- Python test suite: `COLUMNS=200 uv run --no-sync python scripts/run_tests.py` ran 484 tests; 3 existing display assertions in `test_display.py` failed because Rich truncated table columns in the narrow shell environment. Procurement and probe contract tests passed.

## Retirement decision

The interactive agent harness, session persistence, AI provider integrations, TUI/REPL, and session export artifacts are declared out of scope for the Rust MCP server because connected MCP clients own conversation and presentation. The Python implementation, Python lint/type/test configuration, reference workflow, and migration-only scripts were retired for the `0.2.0` Rust MCP release. The parity report and historical reports remain in `docs/reports/` as migration records.
