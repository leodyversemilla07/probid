# probid

[![uv](https://img.shields.io/endpoint?url=https://raw.githubusercontent.com/astral-sh/uv/main/assets/badge/v0.json)](https://github.com/astral-sh/uv)
[![Ruff](https://img.shields.io/endpoint?url=https://raw.githubusercontent.com/astral-sh/ruff/main/assets/badge/v2.json)](https://github.com/astral-sh/ruff)
[![ty](https://img.shields.io/endpoint?url=https://raw.githubusercontent.com/astral-sh/ty/main/assets/badge/v0.json)](https://github.com/astral-sh/ty)

Local-first Philippine public procurement analysis. Probid is migrating from a Python CLI to a Laravel Rust MCP server. The Rust server offers six local cache tools and two live PhilGEPS listing tools. Full notice detail scraping and risk analysis still use the Python implementation.

## Connect the Rust MCP server

With Rust 1.99+ and a native C/C++ build toolchain, run `cargo build --locked` in the repository root. Configure your MCP client to start the resulting binary **without arguments** over stdio. For clients that use `mcpServers`:

```json
{
  "mcpServers": {
    "probid": {
      "command": "/absolute/path/to/probid/target/debug/probid"
    }
  }
}
```

On Windows use a path such as `C:/path/to/probid/target/debug/probid.exe`. Use the full path to avoid launching the Python CLI with the same name.

Call `get_data_status` with `{}` to count notices and awards. The server opens an existing `~/.probid/probid.db` read-only. To use another cache, set `PROBID_CACHE_DIR` in the server environment before launch. An explicit Laravel `DATABASE_URL` takes precedence. A missing database or table yields `null` for unavailable counts; `0` means the table exists but is empty. The tool does not refresh data or assess coverage.

### Explore the cache

| Tool | Example arguments | Result |
| --- | --- | --- |
| `get_data_status` | `{}` | Local notice and award counts |
| `search_notices` | `{"query":"laptop","agency":"DICT","limit":5}` | Matches by reference, title, description or category, newest posted date first |
| `get_notice` | `{"ref_no":"12905086"}` | Exact reference match, or `{"notice":null}` if not cached |
| `search_awards` | `{"agency":"DICT","supplier":"ACME"}` | Awards matching both filters, newest award date first |
| `get_agency` | `{"name":"DICT","limit":5}` | Award statistics, top 10 suppliers by recorded value and recent awards |
| `get_supplier` | `{"name":"ACME","limit":5}` | Award statistics, up to 100 distinct agency names and recent awards |

Search filters are optional literal substrings. Omit them to browse. If `has_more` is true, narrow the search or raise `limit` (default 20, range 1–100). Use a string for `ref_no` to preserve leading zeros. A missing table produces a tool error rather than an empty search result.

Profiles match name substrings, not verified identities. Check `stats.agency_count` or `stats.supplier_count` before attributing a total to one entity. The profile limit applies only to recent awards; statistics include all matching cached rows. Monetary values are PHP decimal strings. A null total means no non-null amounts were recorded. Award totals are not proof of disbursement.

Use record URLs and `scraped_at` to check sources and freshness. Notice `documents` is an array, or `null` if missing or malformed. None of these tools refreshes the cache.

### Check live PhilGEPS listings

Only these two tools contact [PhilGEPS](https://notices.philgeps.gov.ph/). They use the native Laravel Rust HTTP client, require no browser, and do **not** populate or overwrite the SQLite cache.

| Tool | Example arguments | Result |
| --- | --- | --- |
| `search_live_notices` | `{"query":"construction","pages":1}` | Open opportunities, including reference, title, published and closing dates, category and agency when available, and a detail link |
| `list_live_awards` | `{"pages":2}` | Recent award titles, references, displayed PHP amounts and detail links. The listing does not identify suppliers or agencies. |

The search keyword (1–100 characters) goes to PhilGEPS. Do not include private information. Both tools accept 1–3 pages, defaulting to one. Dates and amounts retain the site's display format. For either tool, check `fetched_at`, `pages_read`, `has_more` and `warning` before interpreting `records`. A later page can fail even when the site advertises another page. In that case, the response keeps earlier results and flags incomplete coverage.

A first-page failure produces a tool error, not an empty dataset. Use `search_notices` or `search_awards` to check the local cache separately. A newly listed record may not have a cached detail or profile.

Use `cargo test --locked` to exercise MCP calls, migrations, and model lookups with isolated SQLite data and fake HTTP responses. Laravel developer commands such as `laravel list` remain available.

### Create a separate SQLite database for development

Skip this step to inspect an existing Python cache. **Do not run migrations on that cache.** To create a new database, set this line in the repository's local `.env` file (use a new filename):

```dotenv
DATABASE_URL=sqlite://storage/app/probid-dev.sqlite?mode=rwc
```

From the repository root, run `laravel migrate` or `cargo run --locked -- migrate`. This creates empty `notices` and `awards` tables and their indexes. It does not import or fetch records. Restart the MCP server with the same configuration to see the new counts. Remove the override to resume using the Python cache.

Notices use `ref_no` as a text key. Awards use both `ref_no` and `supplier` so a procurement can have multiple awardees. Amounts use SQLite's REAL affinity for compatibility and Laravel decimal values in Rust. A stored zero alone does not establish a zero price: the Python importer also uses zero for missing amounts.

## Python CLI (migration reference)

The commands and features below refer to the Python application.

- Local-first procurement scrutiny
- Explainable risk flags (not verdicts)
- Constrained, auditable agent steps
- RA 12009 + IRR baseline
- Minimal terminal default (`probid` opens the harness)

See `AGENTS.md` for agent-specific project guidance.

`probid` helps users run local-first, explainable procurement probes from the terminal. It searches PhilGEPS notices, inspects notice details, reviews contract awards, and surfaces reason-coded risk signals through a small set of constrained workflows.

Data source: [PhilGEPS](https://notices.philgeps.gov.ph/) (Philippine Government Electronic Procurement System).

## Features

- Probe data with summary-first, reason-coded findings (`probe`)
- Search procurement notices by keyword
- Fetch full notice details by reference number
- View recent contract awards
- Inspect supplier and agency activity from the local cache
- Detect possible overpricing, repeat awardees, supplier networks, and contract splitting
- Reuse a local SQLite cache to reduce scraping

## Install

```bash
uv sync
# For browser/scraper support (Linux/Mac/Windows):
# uv sync --all-extras
# playwright install chromium
```

## Tests

```bash
# Run the probing-agent package test suite
python3 scripts/run_tests.py

# Or use the shell wrapper
./test.sh

# Run a single contract test directly
PYTHONPATH=packages/probing-agent/src:packages/agent/src:packages/ai/src:packages/tui/src python3 -m unittest packages/probing-agent/tests/test_probe_output_contract.py -v
```

## Linting & Formatting

```bash
# Run linter
make lint
# or
uv run ruff check packages/

# Format code
make format
# or
uv run ruff format packages/

# Check linting and formatting (CI)
make check
```

## Type Checking

```bash
# Run type checker
make type
# or
uv run ty check

# With specific output format
uv run ty check --output-format github
```

## Workspace commands

```bash
# Install dependencies
uv sync

# Show CLI help
probid --help

# Run the full active package test suite
python3 scripts/run_tests.py

# Open the interactive harness
probid
```

## Usage

```bash
# Open minimal terminal probing agent harness (default)
probid

# One-shot query mode (text)
probid -q "probe laptop"

# One-shot query mode with explicit provider
probid -q "probe laptop" --provider deterministic

# One-shot query mode (JSON)
probid -q "probe laptop" --json-output

# Continue the most recent persisted session for follow-ups
probid -q "explain the top finding" --session-dir .probid-sessions --continue-recent --json-output

# Emit only export content from an export-oriented follow-up
probid -q "turn this into json" --session-dir .probid-sessions --continue-recent --export-output --json-output

# Write markdown export directly to a file
probid -q "make this a markdown report" --session-dir .probid-sessions --continue-recent --export-output --output report.md

# Write structured export directly to a .json file (format inferred)
probid -q "turn this into json" --session-dir .probid-sessions --continue-recent --export-output --output export.json

# Write handoff export directly to a .json file
probid -q "generate a handoff note for another analyst" --session-dir .probid-sessions --continue-recent --export-output --output handoff.json

# Write a CSV summary directly to a .csv file
probid -q "export a csv summary" --session-dir .probid-sessions --continue-recent --export-output --output summary.csv

# Write a case timeline directly to a markdown file
probid -q "make this a case timeline" --session-dir .probid-sessions --continue-recent --export-output --output timeline.md

# Write a findings table directly to a markdown file
probid -q "turn this into a findings table" --session-dir .probid-sessions --continue-recent --export-output --output findings-table.md

# Inspect persisted export metadata from the current session
probid -q "show last export destination" --session-dir .probid-sessions --continue-recent --json-output
probid -q "what was the last export format?" --session-dir .probid-sessions --continue-recent --json-output
probid -q "list prior exports" --session-dir .probid-sessions --continue-recent --json-output

# Re-export the last persisted artifact to a new file without rerunning tools
probid -q "re-export the last artifact" --session-dir .probid-sessions --continue-recent --export-output --output export-copy.json

# Re-export a format-specific artifact alias
probid -q "re-export the last markdown report" --session-dir .probid-sessions --continue-recent --export-output --output report-copy.md

# Inspect persisted export artifacts directly via subcommand
probid exports --session-dir .probid-sessions
probid exports --session-dir .probid-sessions --json
probid exports --session-dir .probid-sessions --format markdown
probid exports --session-dir .probid-sessions --session-id abcd1234
probid exports --session-dir .probid-sessions --all
probid exports --session-dir .probid-sessions --limit 10
probid exports --session-dir .probid-sessions --all --format json --limit 20

# Open explicit agent harness shell (same REPL)
probid agent

# Open explicit agent harness shell with provider
probid agent --provider deterministic

# Enable local session logging (off by default)
PROBID_AGENT_LOG_SESSION=1 probid -q "probe laptop" --json-output

# Note:
# - use .md / .markdown for markdown-style exports (report, timeline, findings table)
# - use .csv for CSV summary exports
# - use .json for structured exports (json, case summary, handoff)
# - mismatched extensions are rejected with a clear error

# Probe procurement data (summary-first)
probid probe "laptop"

# Probe with confidence filter
probid probe "laptop" --min-confidence medium

# Probe with capped findings
probid probe "laptop" --max-findings 3

# Probe with explainers (evidence + caveats)
probid probe "laptop" --why

# Probe as machine-readable JSON
probid probe "laptop" --json

# Search procurement notices
probid search "laptop"
probid search "server" --pages 3 --detail

# Fetch a specific notice
probid detail 12905086
probid detail 12905086 --cache-only
probid detail 12905086 --force

# List contract awards
probid awards
probid awards --agency "DICT" --supplier "ACME"

# Supplier profile
probid supplier "ACME CORPORATION"

# Agency profile
probid agency "DICT"

# Detect overpricing
probid overprice "laptop" --threshold 150

# Find repeat awardees
probid repeat --min-count 3

# Supplier network analysis
probid network "ACME CORPORATION"

# Detect contract splitting
probid split "DICT" --gap-days 30

# List all agencies
probid agencies
```

Tip: use `--cache-only` on `probe`, `search`, and `awards` to query the local SQLite cache without scraping.

Tip: in interactive mode (`probid`), type `/prompt` to view the active agent system prompt.
Tip: `/tools` shows strict CLI-parity capabilities, and `/mode` prints runtime mode toggles.
Tip: use `/clear` to redraw the minimal terminal harness shell.

## Export workflows

A typical export flow is:

1. run an investigation in one-shot mode or interactive mode
2. continue the same session with `--session-dir` and `--continue-recent`
3. ask for an export-oriented follow-up
4. emit to stdout with `--export-output` or write to disk with `--output`
5. optionally inspect the persisted export artifact log with a session-aware follow-up

Examples:

```bash
# Step 1: run an investigation and persist the session
probid -q "probe laptop awards" --session-dir .probid-sessions --json-output

# Step 2: export structured JSON content only
probid -q "turn this into json" \
  --session-dir .probid-sessions \
  --continue-recent \
  --export-output \
  --output export.json

# Step 3: export a markdown report
probid -q "make this a markdown report" \
  --session-dir .probid-sessions \
  --continue-recent \
  --export-output \
  --output report.md

# Step 4: export a handoff artifact for another analyst
probid -q "generate a handoff note for another analyst" \
  --session-dir .probid-sessions \
  --continue-recent \
  --export-output \
  --output handoff.json

# Step 5: export a CSV analyst summary
probid -q "export a csv summary" \
  --session-dir .probid-sessions \
  --continue-recent \
  --export-output \
  --output summary.csv

# Step 6: export a case timeline
probid -q "make this a case timeline" \
  --session-dir .probid-sessions \
  --continue-recent \
  --export-output \
  --output timeline.md

# Step 7: export a findings table
probid -q "turn this into a findings table" \
  --session-dir .probid-sessions \
  --continue-recent \
  --export-output \
  --output findings-table.md

# Step 8: inspect export history from the same persisted session
probid -q "show last export destination" \
  --session-dir .probid-sessions \
  --continue-recent \
  --json-output

probid -q "list prior exports" \
  --session-dir .probid-sessions \
  --continue-recent \
  --json-output
```

Export audit follow-ups:

- `show last export destination`
- `what was the last export format?`
- `list prior exports`
- `re-export the last artifact`
- `re-export the last markdown report`
- `re-export the last json export`
- `re-export the last csv summary`

These prompts read persisted `export_artifact` session events and return memory-based explain responses without rerunning probe tools. Re-export prompts reconstruct the stored export payload so it can be written again with `--export-output --output ...`.

If you want direct inspection without a natural-language follow-up, use `probid exports` to list persisted export artifacts for the most recent session. You can also filter with `--format` or target a specific session via `--session-id` using either the full id or a unique prefix.

Manual validation example:

```bash
probid -q "probe laptop awards" --session-dir .probid-sessions --json-output
probid -q "turn this into json" --session-dir .probid-sessions --continue-recent --export-output --output export.json
probid -q "show last export destination" --session-dir .probid-sessions --continue-recent --json-output
probid -q "list prior exports" --session-dir .probid-sessions --continue-recent --json-output
probid -q "re-export the last artifact" --session-dir .probid-sessions --continue-recent --export-output --output export-copy.json
```

Expected behavior:

- `export.json` is written successfully
- `show last export destination` reports that file path from session memory
- `list prior exports` includes the recent JSON export entry
- `re-export the last artifact` writes an equivalent export payload to `export-copy.json`

Extension rules:

- `.md` / `.markdown` for markdown-style exports such as reports, timelines, and findings tables
- `.csv` for CSV summary exports
- `.json` for structured exports such as JSON, compact case summary, and handoff payloads
- mismatched extensions are rejected with a clear CLI error

## Reason codes

`probe` findings use reason codes for explainability:

- R1: Repeat supplier concentration
- R2: Near-ABC award pattern
- R3: Potential split contracts in short interval
- R4: Procurement mode outlier frequency (excluding unknown mode labels)
- R5: Abnormal budget-utilization spread for similar category
- R6: Single-agency dependence risk (supplier)
- R7: Sparse/low-confidence data warning
- R8: Beneficial ownership disclosure gap (data unavailable locally)

`probe` summary also includes a data-quality gate:
- `adequate`: enough local volume for initial triage signal
- `limited`: use wider query/pages for stronger confidence
- `constrained`: very sparse local data; findings are low-confidence

## Packages

| Package | Purpose | Status |
|---|---|---|
| `packages/probing-agent/` | Interactive terminal probing agent CLI and current working app package | active |
| `packages/agent/` | Shared agent-core abstractions extracted and tested (30 tests) | extracted |
| `packages/ai/` | Future provider/model integration layer | experimental |
| `packages/tui/` | Future terminal UI primitives | experimental |
| `packages/web-ui/` | Future browser UI package | experimental |

Today, the main implementation lives in `packages/probing-agent/`. The `packages/agent/` package contains reusable runtime primitives extracted for future reuse.

## Project structure

`probid` follows a pi-mono-style packages layout, with Python packages organized by responsibility.

```text
probid
├── README.md
├── AGENTS.md
├── pyproject.toml
├── scripts
│   └── run_tests.py
└── packages
    ├── ai                     # AI client layer
    │   └── src/probid_ai
    ├── agent                  # reusable agent-core
    │   ├── src/probid_agent
    │   └── tests/
    ├── probing-agent          # main CLI app
    │   ├── src/probid_probing_agent
    │   └── tests/
    ├── tui                    # terminal UI components
    └── web-ui                 # web UI rendering
```

## Packages

| Package | Purpose | Status | Tests |
|---------|---------|--------|-------|
| `probing-agent/` | Main CLI application | **active** | 86 |
| `agent/` | Reusable agent runtime primitives | extracted | 30 |
| `ai/` | AI client layer (OpenAI-compatible) | extracted | 20 |
| `tui/` | Terminal UI components | extracted | 36 |
| `web-ui/` | Web UI rendering | extracted | 15 |

**Total: 197 tests passing**


## How the project works

```mermaid
flowchart TD
    User["User runs probid command"] --> CLI["CLI entrypoint\npackages/probing-agent/src/probid_probing_agent/cli.py"]
    CLI --> Commands["CLI helpers + commands\npackages/probing-agent/src/probid_probing_agent/cli/*"]
    CLI --> Harness["Probing agent runtime\npackages/probing-agent/src/probid_probing_agent/core/*"]

    Commands -->|fetch live data| Source["PhilGEPS scraper\npackages/probing-agent/src/probid_probing_agent/core/sources/philgeps.py"]
    Commands -->|read/write local data| Cache["SQLite cache\npackages/probing-agent/src/probid_probing_agent/core/data/cache.py"]
    Commands -->|run heuristics| Detectors["Analysis engine\npackages/probing-agent/src/probid_probing_agent/core/analysis/detectors.py"]
    Commands -->|render output| UI["Terminal display\npackages/probing-agent/src/probid_probing_agent/core/ui/display.py"]
    Harness --> Cache
    Harness --> Detectors
    Harness --> UI

    Source --> Cache
    Cache --> Detectors
    Detectors --> UI
```

### Responsibilities

- `packages/probing-agent/src/probid_probing_agent/cli.py` — thin Click entrypoint
- `packages/probing-agent/src/probid_probing_agent/cli/` — CLI helpers and command wiring
- `packages/probing-agent/src/probid_probing_agent/core/` — runtime, session, tools, planner, providers, procurement logic
- `packages/probing-agent/src/probid_probing_agent/modes/interactive/` — interactive harness mode
- `packages/agent/src/probid_agent/` — generic agent-core abstractions
- `packages/ai/src/probid_ai/` — future AI/provider integration layer
- `packages/tui/src/probid_tui/` — future terminal UI primitives

## Cache

Data is stored locally at:

```text
~/.probid/probid.db
```

Override the cache directory with:

```bash
export PROBID_CACHE_DIR=/path/to/cache-dir
```

## License

MIT
