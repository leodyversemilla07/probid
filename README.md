# probid

[![uv](https://img.shields.io/endpoint?url=https://raw.githubusercontent.com/astral-sh/uv/main/assets/badge/v0.json)](https://github.com/astral-sh/uv)
[![Ruff](https://img.shields.io/endpoint?url=https://raw.githubusercontent.com/astral-sh/ruff/main/assets/badge/v2.json)](https://github.com/astral-sh/ruff)
[![ty](https://img.shields.io/endpoint?url=https://raw.githubusercontent.com/astral-sh/ty/main/assets/badge/v0.json)](https://github.com/astral-sh/ty)

**Probid is a local-first Model Context Protocol (MCP) server for Philippine public procurement.** Connect it to an MCP client to search [PhilGEPS](https://notices.philgeps.gov.ph/) notices, review awards, and explore the agencies and suppliers behind them. Your client handles the conversation. Probid returns structured records, source links, and coverage limits.

The Laravel Rust server runs over stdio. Thirteen tools read a local SQLite cache, five fetch public listings and details from PhilGEPS, and one can refresh selected records when explicitly enabled. Neither a web frontend nor an LLM API key is required. The [Python CLI](#python-cli-migration-reference) remains available as a migration reference.

Probid flags patterns for review, not legal violations. Procurement analysis uses [RA 12009](docs/ra-12009.md) and its [implementing rules](docs/ra-12009-irr.md) as the baseline. Treat RA 9184 assumptions as legacy unless explicitly requested.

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

### Read procurement law offline

Use your MCP client's resource browser (`resources/list`) for the complete Markdown snapshots. For a smaller excerpt, use a section URI with `resources/read`. The server advertises both patterns through `resources/templates/list`.

| Document | Full resource | Example: section 39 |
| --- | --- | --- |
| Republic Act No. 12009 | `probid://law/ra-12009` | `probid://law/ra-12009/section/39` |
| Implementing Rules and Regulations (IRR) | `probid://law/ra-12009-irr` | `probid://law/ra-12009-irr/section/39` |

Use an integer from 1 to 117 without leading zeros. To read IRR subsection 39.2, request section 39, which includes its subsections. Each excerpt retains the document title, source URL and retrieval date. These are bundled snapshots, not a live legal database. Verify the original text, amendments and transition rules applicable on the procurement date before relying on an excerpt.

### Start an investigation with a prompt

Choose a prompt in your client (`prompts/list`) and supply an exact name from the cache. For example, send `{"name":"review_contract_splitting","arguments":{"agency":"DICT"}}` to `prompts/get`.

| Prompt | Required argument | Attached Act and IRR excerpts |
| --- | --- | --- |
| `investigate_agency` | `agency` | §26, modes of procurement |
| `investigate_supplier` | `supplier` | §82, declaration of beneficial ownership |
| `review_contract_splitting` | `agency` | §39, splitting of government contracts |

Retrieving a prompt returns instructions and two source excerpts. It does not execute tools, contact PhilGEPS or update SQLite. Your client decides whether to run the suggested read-only checks. A name must contain 1–256 characters, cannot be blank and cannot include control characters.

### Explore the cache

| Tool | Example arguments | Result |
| --- | --- | --- |
| `get_data_status` | `{}` | Local notice and award counts |
| `search_notices` | `{"query":"laptop","agency":"DICT","limit":5}` | Matches by reference, title, description or category, newest posted date first |
| `get_notice` | `{"ref_no":"12905086"}` | Exact reference match, or `{"notice":null}` if not cached |
| `search_awards` | `{"agency":"DICT","supplier":"ACME"}` | Awards matching both filters, newest award date first |
| `get_agency` | `{"name":"DICT","limit":5}` | Award statistics, top 10 suppliers by recorded value and recent awards |
| `get_supplier` | `{"name":"ACME","limit":5}` | Award statistics, up to 100 distinct agency names and recent awards |
| `get_supplier_network` | `{"supplier":"ACME"}` | Other suppliers with cached awards at two or more of the same agencies |
| `find_repeat_awardees` | `{"min_count":3,"limit":10}` | Suppliers ranked by distinct award references across all agencies |
| `compare_category_budgets` | `{"category":"laptop","threshold_pct":200}` | Category averages, lowest and highest notice budgets, and percentage spreads |
| `probe_procurement` | `{"query":"laptop","min_confidence":"medium"}` | Consolidated summary, R1–R6 findings, risk map, evidence and limitations across matching cached notices and awards |
| `analyze_awards` | `{"agency":"DICT","year":2026}` | Repeat suppliers, near-budget awards and possible split-contract clusters for one **exact** agency |
| `analyze_notices` | `{"agency":"DICT","year":2026}` | Procurement-mode concentration and category budget spreads for one **exact** agency |
| `analyze_supplier` | `{"supplier":"ACME"}` | Single-agency concentration for one supplier across all cached years |

Search filters are optional literal substrings. Omit them to browse. If `has_more` is true, narrow the search or raise `limit` (default 20, range 1–100). Use a string for `ref_no` to preserve leading zeros. A missing table produces a tool error rather than an empty search result.

Profiles match name substrings, not verified identities. Check `stats.agency_count` or `stats.supplier_count` before attributing a total to one entity. The profile limit applies only to recent awards; statistics include all matching cached rows. Monetary values are PHP decimal strings. A null total means no non-null amounts were recorded. Award totals are not proof of disbursement.

For `get_supplier_network`, copy the **exact supplier name** from an award. The tool ignores outer spaces and ASCII case when comparing supplier and agency names. It skips blank or “Unknown” names and records without references. Across all cached years, `agency_count` counts distinct agencies and `agencies_served` lists up to 100 of them.

The tool ranks up to 20 `peers` by distinct shared agencies, not by number of awards. Check `has_more_peers` for additional matches. Each peer includes paired award references, URLs and scrape times for up to five shared agencies. **This does not show who bid against whom.** Check the original bid records before inferring competition or any relationship between suppliers.

Use record URLs and `scraped_at` to check sources and freshness. Notice `documents` is an array, or `null` if missing or malformed. None of these tools refreshes the cache.

### Compare records across the cache

Use these reports to explore **all cached agencies and years** before narrowing an investigation to one agency. Pass `{}` for the defaults. Both tools rank complete groups before applying `limit` (default 20, range 1–100). `has_more` means additional groups qualified. Neither tool measures how complete the cache is.

**Repeat awardees.** `find_repeat_awardees` requires at least `min_count` distinct references per supplier (default 3, range 2–100). It groups names ignoring outer spaces and ASCII case. It skips missing references and blank or “Unknown” supplier names. `agency_count` counts distinct known agencies. A supplier can qualify with awards from just one agency.

Compare `award_count` (rows) with `distinct_references`. Name variants on the same reference count once toward the minimum, but `total_value_php` sums all non-null recorded amounts, including possible duplicates. Check `amounts_recorded` and the sample of up to five distinct references before attributing a total. Frequent awards alone do not establish misconduct.

**Category budgets.** `compare_category_budgets` includes categories with at least two positive notice budgets, even when both come from one agency. Check `agency_count` for cross-agency coverage. The optional `category` filter matches a literal substring of the category **or title** before grouping. For example, `{"category":"laptop"}` compares only matching notices, not every notice in their categories.

The report shows the average and the two source notices at the extremes. It ranks categories by `(highest − lowest) / lowest × 100` before rounding. `exceeds_threshold` marks spreads **strictly above** `threshold_pct` (default 200); it does not filter the list. A ₱100,000 to ₱300,000 spread is exactly 200%, so it is unmarked here but meets the inclusive agency-level R5 benchmark. These are project budgets, not unit prices. Compare quantities, specifications and dates before drawing conclusions.

### Screen an agency's cached awards

Copy the entire `agency` value from a `search_awards` result. Unlike a profile search, `analyze_awards` does not combine agencies with similar names. It makes no network requests. For example:

```json
{
  "agency": "DICT",
  "year": 2026,
  "repeat_min_count": 3,
  "split_gap_days": 30,
  "split_benchmark_php": 2000000
}
```

Only `agency` is required. Omit `year` to include all cached dates. A year filter matches the `YYYY-` prefix and excludes undated awards. The tool refuses scopes over 2,000 rows rather than reporting a share from a truncated sample.

- **R1 — repeat supplier concentration.** A supplier appears on at least `repeat_min_count` distinct references (default 3, range 2–100). Names are trimmed and lowercased, not verified identities. The percentage measures the supplier's share of distinct nonblank references, **not** its share of spending. Several suppliers can appear on one reference, so percentages can sum to more than 100%.
- **R2 — awards near the approved budget for the contract (ABC).** At least three awards to one named supplier fall between 98.5% and 100% of the recorded ABC, inclusive. This check is independent of `repeat_min_count`. It uses single-award references with positive amounts and budgets. Compare `evidence.reference_count` with `comparable_count` for that supplier. A close match can reflect accurate budgeting.
- **R3 — possible contract splitting.** At least two single-award references have valid dates, nonblank titles and amounts from 70% inclusive to 100% exclusive of the benchmark. Each title shares at least half the smaller set of distinct, case-insensitive words with the first title. Consecutive dates must be at most `split_gap_days` apart (default 30, range 1–90). The entire cluster may span longer.

The default ₱2,000,000 benchmark is a screening choice, **not a universal legal threshold**. Set `split_benchmark_php` to a whole-peso value from 1 to 1,000,000,000. Check the applicable procurement mode, entity classification and rules for the award date. [RA 12009 IRR §34](docs/ra-12009-irr.md#section-34-small-value-procurement) describes differing small-value limits. [Section 39](docs/ra-12009-irr.md#section-39-prohibition-on-splitting-of-government-contracts) distinguishes prohibited splitting from permissible lots and phases. Titles and amounts alone cannot establish intent.

Check `coverage_note`, `distinct_references` and `split_candidates` before interpreting results. Confidence describes a pattern in the cache: low below five distinct references, medium otherwise. No findings does not establish absence of risk. Each rule returns up to five groups, largest first; `more_findings` indicates omitted groups. Evidence includes up to five source rows and a total across positive amounts in the full group. Missing amounts and legacy zero placeholders do not contribute; the total is null if none are positive.

### Check notice budgets and supplier concentration

`analyze_notices` accepts an exact `agency` from `search_notices` and an optional `year` based on the **posting** date. It checks only that scope, not similarly named agencies or other years.

- **R4 — procurement mode concentration.** With at least ten known modes, a mode accounting for 80% or more of those notices triggers review. Blank and unknown labels do not count toward the denominator. Check `known_mode_count` against `rows_scanned` for missing data.
- **R5 — category budget spread.** Within each category, the highest positive budget must be at least three times the lowest (a 200% increase). The tool returns up to three categories, largest relative spread first, with both source records. These are whole-project budgets, **not unit prices**. Compare quantities and specifications before interpreting a difference.

`analyze_supplier` takes one exact `supplier` name, ignoring outer spaces and ASCII case. It checks **all** cached agencies and years. **R6** appears only if at least three distinct references belong to one agency and no matching row lacks a known agency. This low-confidence observation does not establish financial dependence. Verify name variants and cache coverage before drawing conclusions.

Both tools refuse to analyze more than 2,000 matching rows. Like `analyze_awards`, they return data limitations separately from findings:

- **R7 — sparse data.** Fewer than five award references, fewer than ten known notice modes, or no category with two comparable budgets, depending on the tool.
- **R8 — ownership data unavailable.** Award and supplier reports explain that the cache has no beneficial ownership fields. This is a limitation of Probid, **not** evidence of a missing disclosure.

### Run a consolidated investigation report

`probe_procurement` combines the scoped cached data into one read-only triage report. It does not fetch live data or refresh the cache. Both filters are optional:

- `query` is a literal, case-insensitive substring (1–100 printable characters). It searches notice title, category, description and reference, and award title, supplier and reference. It does not search notice agency.
- `agency` is a literal, case-insensitive substring of the agency name in both tables. It can match several similarly named agencies. Omit both filters to scan the whole cache, or narrow the scope before interpreting a report.

Unlike `analyze_awards` and `analyze_notices`, these filters are substrings rather than exact names. In particular, `analyze_supplier` requires an exact supplier name, while `probe_procurement` can include name variants through its substring filters. Percent signs and underscores are matched literally, not as search wildcards. The report refuses a scope with more than 2,000 matching award rows or more than 2,000 matching notice rows instead of computing shares from a truncated sample.

The report contains:

- `scope` — the resolved filters and thresholds. `min_confidence` defaults to `low`; `max_findings` defaults to 5 (range 1–100). The award detectors also accept `repeat_min_count` (default 3, range 2–100), `split_gap_days` (default 30, range 1–90) and `split_benchmark_php` (default 2,000,000, range 1–1,000,000,000).
- `summary` — `records_scanned`, notice and award counts, distinct award references, `agencies_touched` (distinct known agency names, ignoring case), `amounts_recorded`, `total_known_value_php`, returned `finding_count`, and `data_quality_status` with a note. Status is `constrained` when there are fewer than five awards **and** fewer than ten notices, `limited` when there are fewer than 15 awards **or** fewer than 25 notices, and `adequate` otherwise. Adequate volume does not establish cache completeness.
- `findings` — R1–R6 leads sorted by severity (`high`, `medium`, `low`) then confidence (`high`, `medium`, `low`), filtered by `min_confidence` and cut to `max_findings`. Each finding carries a summary, confidence, structured evidence, caveat, sampled references and follow-up checks. R1/R6 use distinct references for their thresholds but report `row_count` and recorded totals across all matching rows; duplicate rows can affect totals. R2/R3 operate only on single-award references. R5 returns every qualifying category before the global finding limit is applied.
- `risk_map` — counts by reason code for the **returned** findings only. `more_findings` is true when confidence-filtered findings were omitted by `max_findings`; raise the limit or narrow `min_confidence` to inspect them.
- `limitations` — **R7** flags fewer than five award rows or fewer than ten notice rows in scope; **R8** always notes that the cache has no beneficial ownership fields. Like the other Rust analysis tools, R7 and R8 are limitations rather than findings or risk-map entries.
- `caveat` — a reminder that these are screening indicators from the local cache, not proof of wrongdoing. Check source URLs, `scraped_at` timestamps, coverage gaps and alternative explanations before drawing conclusions.

### Check live PhilGEPS listings and details

These five tools contact [PhilGEPS](https://notices.philgeps.gov.ph/) through the native Laravel Rust HTTP client. They require no browser and do **not** update your cache.

| Tool | Example arguments | Result |
| --- | --- | --- |
| `search_live_notices` | `{"query":"construction","pages":1}` | Open opportunities, including reference, title, published and closing dates, category and agency when available, and a detail link |
| `list_live_agencies` | `{"pages":1}` | PhilGEPS “View By Agency” directory: position (`rank`), name and open opportunity count. Position is not a ranking by volume. |
| `list_live_awards` | `{"pages":2}` | Recent award titles, references, displayed PHP amounts and detail links. The listing does not identify suppliers or agencies. |

The search keyword (1–100 characters) goes to PhilGEPS. Do not include private information. All three listing tools accept 1–3 pages, defaulting to one. Dates and amounts in listings retain the site's display format.

Check these fields before interpreting `records`:

- `fetched_at` and `pages_read` show when Probid finished and how many result pages it accepted.
- `reported_total` is the first count PhilGEPS displayed, or `null` if unavailable. It is not a guarantee that every listing can be retrieved. `has_more` means the site advertised another page, even if that page failed.
- `warning` explains incomplete coverage, a changed count or a broken pager. Probid keeps verified rows and deduplicates notices by reference, not by link formatting. Awards with different detail links can share a reference. The agency directory uses the next page’s first rank to detect repeated or skipped pages.

A table containing only column headings is not proof of zero matches. Probid retries it once within the same two-attempt budget used for transient HTTP failures. If the first page still fails, the tool returns an error. An explicit no-match message returns an empty list. Use `search_notices` or `search_awards` to check the local cache separately.

For details, pass a notice reference or copy the entire `url` from a recent award record:

| Tool | Example arguments | Result |
| --- | --- | --- |
| `get_live_notice` | `{"ref_no":"13129232"}` | Title, agency, budget and currency, description, procurement mode, status, dates and displayed closing time when available |
| `get_live_award` | `{"award_url":"https://notices.philgeps.gov.ph/GEPSNONPILOT/R4/R3_AwardNotice_AwardAbstract.html?RefID=13233227&LineItemID=1&OrgID=313051&AwardID=6295591"}` | Posted or updated award, procuring agency, named suppliers, contract amount, budget, procurement mode and award date |

Detail records include the source URL and `scraped_at`. Dates use YYYY-MM-DD. A missing amount is not zero. An award lookup makes several requests to the site's public JSON services; the contract amount is not a separate payment to each supplier.

### Refresh selected records

`refresh_procurement_data` is the only tool that writes to SQLite. It is disabled by default. **Never point it at your Python cache.**

1. [Create and migrate a separate database](#create-a-separate-sqlite-database-for-development). Use a `sqlite://` URL ending in `.sqlite?mode=rw` or `.sqlite?mode=rwc`, without separate read or write endpoints.
2. Start the server with that `DATABASE_URL` and `PROBID_ALLOW_REFRESH=true`.
3. Call `refresh_procurement_data` with `{"ref_no":"13129232"}` to refresh a notice. To refresh an award, pass the same `award_url` argument as for `get_live_award`. Supply both arguments to refresh both records for the same reference.

The tool returns the fetched records after commit. It does not run migrations or import whole pages. A failed lookup or write leaves both records unchanged. Refresh requires a named agency, a verified PHP currency for notice budgets, and exactly one supplier per award. It rejects a different award URL for an existing reference and supplier. Existing notice documents are preserved. The cache stores procurement mode in the legacy `notice_type` and `bid_type` columns; use live details for status and closing time.

## Developing Probid

[`AGENTS.md`](AGENTS.md) and the four [project skills](.agents/skills/) are adapted from the [Laravel Rust v0.4.0 scaffold](https://github.com/laravel/rust/tree/v0.4.0) for MCP development, SQLite, testing, and framework upgrades.

| Location | Responsibility |
| --- | --- |
| `src/main.rs`, `src/app.rs`, `src/config/` | Start MCP without arguments, dispatch Laravel developer commands with arguments, and configure the application and database. |
| `src/routes/mcp.rs`, `src/mcp/` | Register tools, resources and prompts. Validate inputs and run framework-dependent handlers in a Laravel application scope. Reserve stdout for MCP messages; send diagnostics to stderr. |
| `docs/ra-12009.md`, `docs/ra-12009-irr.md` | Legal snapshots embedded at compile time. After updating them, rebuild and run `cargo test --locked --test mcp law::` to check section boundaries and prompt attachments. |
| `src/services/philgeps/` | Fetch and parse public WebForms pages and award JSON responses. Keep cookies per lookup, submit current hidden fields, use numbered page links, and report incomplete results. |
| `src/models/`, `database/migrations/` | Map cache records and define forward-only migrations. Preserve text notice references and the composite award key. |
| `tests/` | Exercise MCP calls, migrations, and model lookups with isolated SQLite databases and Laravel HTTP fakes. |

Prefer cached records unless the user asks for live data. Preserve source URLs, timestamps, and missing values. Never infer a supplier or agency from a search filter. When adding a risk indicator, document its trigger, supporting fields, confidence, and a plausible false positive.

Run these checks from the repository root:

```bash
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

For a smoke test, connect an MCP client to the built binary, list tools, and call `get_data_status` with `{}`. Keep the Python implementation as a behavioral reference until the equivalent Rust workflows are verified.

### Python migration coverage

- Python’s `network` lookup uses a supplier substring. Rust’s `get_supplier_network` requires an exact name so that similarly named suppliers do not contribute unrelated agencies. It returns `peers` even when the list is empty.
- `list_live_agencies` replaces the browser-based directory lookup. A single page can be valid without a page selector. For multiple pages, Probid submits the directory form and verifies the returned ranks.
- Python’s `repeat` and `overprice` map to `find_repeat_awardees` and `compare_category_budgets`, not the agency-scoped R1 and R5 checks. Rust uses distinct references for the repeat minimum instead of counting rows, and treats search wildcards literally.
- Python’s `probe` maps to `probe_procurement`. Its optional query and agency filters remain literal case-insensitive substrings, but the Rust report returns `scope` instead of `metadata`, omits `pages_scanned` because it reads the whole matching cache, and uses `_php` monetary field names with decimal values. Reports do not add a `generated_at` timestamp; sampled evidence keeps each row’s `scraped_at`. R2/R3 use single-award references, R6 requires no missing agency rows, and R7/R8 are returned in `limitations` rather than `findings`/`risk_map`.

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

## Python project structure

The Python CLI lives in `packages/probing-agent/`. The Rust MCP server lives in `src/` and is described under [Developing Probid](#developing-probid).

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


## How the Python CLI works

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
