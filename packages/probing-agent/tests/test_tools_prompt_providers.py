"""Unit tests for tools, prompt, and provider modules."""

import sqlite3
import unittest

from probid_agent.agent import ToolRegistry
from probid_probing_agent.core.prompt import SYSTEM_PROMPT, get_system_prompt
from probid_probing_agent.core.tools import AgentToolAdapter, build_tool_registry


def _make_conn():
    """Create an in-memory SQLite database with schema."""
    conn = sqlite3.connect(":memory:")
    conn.row_factory = sqlite3.Row
    conn.execute("PRAGMA journal_mode=WAL")
    conn.execute("PRAGMA foreign_keys=ON")
    conn.executescript(
        """
        CREATE TABLE IF NOT EXISTS notices (
            ref_no TEXT PRIMARY KEY,
            title TEXT NOT NULL,
            agency TEXT NOT NULL,
            notice_type TEXT DEFAULT '',
            category TEXT DEFAULT '',
            area_of_delivery TEXT DEFAULT '',
            posted_date TEXT DEFAULT '',
            closing_date TEXT DEFAULT '',
            approved_budget REAL DEFAULT 0,
            description TEXT DEFAULT '',
            url TEXT DEFAULT '',
            documents TEXT DEFAULT '[]',
            scraped_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS awards (
            ref_no TEXT NOT NULL,
            project_title TEXT NOT NULL,
            agency TEXT NOT NULL,
            supplier TEXT NOT NULL,
            award_amount REAL DEFAULT 0,
            award_date TEXT DEFAULT '',
            approved_budget REAL DEFAULT 0,
            bid_type TEXT DEFAULT '',
            url TEXT DEFAULT '',
            scraped_at TEXT NOT NULL,
            PRIMARY KEY (ref_no, supplier)
        );
    """
    )
    return conn


def _insert_notice(conn, **overrides):
    defaults = {
        "ref_no": "N001",
        "title": "Laptop Procurement",
        "agency": "DICT",
        "notice_type": "Goods",
        "category": "IT Equipment",
        "area_of_delivery": "NCR",
        "posted_date": "2024-01-01",
        "closing_date": "2024-02-01",
        "approved_budget": 500000,
        "description": "Procurement of laptops",
        "url": "",
        "documents": "[]",
        "scraped_at": "2024-01-01T00:00:00",
    }
    defaults.update(overrides)
    conn.execute(
        """INSERT OR REPLACE INTO notices
        (ref_no, title, agency, notice_type, category, area_of_delivery,
         posted_date, closing_date, approved_budget, description, url,
         documents, scraped_at)
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)""",
        (
            defaults["ref_no"],
            defaults["title"],
            defaults["agency"],
            defaults["notice_type"],
            defaults["category"],
            defaults["area_of_delivery"],
            defaults["posted_date"],
            defaults["closing_date"],
            defaults["approved_budget"],
            defaults["description"],
            defaults["url"],
            defaults["documents"],
            defaults["scraped_at"],
        ),
    )
    conn.commit()


def _insert_award(conn, **overrides):
    defaults = {
        "ref_no": "R001",
        "project_title": "Laptop Procurement",
        "agency": "DICT",
        "supplier": "ACME Corp",
        "award_amount": 100000,
        "award_date": "2024-01-15",
        "approved_budget": 120000,
        "bid_type": "Lowest Calculated Bid",
        "url": "",
        "scraped_at": "2024-01-20T00:00:00",
    }
    defaults.update(overrides)
    conn.execute(
        """INSERT OR REPLACE INTO awards
        (ref_no, project_title, agency, supplier, award_amount, award_date,
         approved_budget, bid_type, url, scraped_at)
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)""",
        (
            defaults["ref_no"],
            defaults["project_title"],
            defaults["agency"],
            defaults["supplier"],
            defaults["award_amount"],
            defaults["award_date"],
            defaults["approved_budget"],
            defaults["bid_type"],
            defaults["url"],
            defaults["scraped_at"],
        ),
    )
    conn.commit()


# ── Prompt tests ──


class PromptTests(unittest.TestCase):
    def test_system_prompt_is_nonempty_string(self):
        self.assertIsInstance(SYSTEM_PROMPT, str)
        self.assertTrue(len(SYSTEM_PROMPT) > 100)

    def test_get_system_prompt_returns_same_value(self):
        self.assertEqual(get_system_prompt(), SYSTEM_PROMPT)

    def test_system_prompt_mentions_procurement(self):
        self.assertIn("procurement", SYSTEM_PROMPT.lower())

    def test_system_prompt_mentions_guardrails(self):
        self.assertIn("Guardrails", SYSTEM_PROMPT)

    def test_system_prompt_mentions_output_contract(self):
        self.assertIn("Output contract", SYSTEM_PROMPT)


# ── AgentToolAdapter tests ──


class AgentToolAdapterProbeTests(unittest.TestCase):
    def test_probe_returns_findings(self):
        conn = _make_conn()
        adapter = AgentToolAdapter(conn)
        result = adapter.probe(query="laptop")
        self.assertIn("findings", result)
        self.assertIn("summary", result)

    def test_probe_respects_max_findings(self):
        conn = _make_conn()
        for i in range(10):
            _insert_award(conn, ref_no=f"R{i:03d}", supplier=f"SUPPLIER_{i}")
        adapter = AgentToolAdapter(conn)
        result = adapter.probe(query="", max_findings=2)
        self.assertLessEqual(len(result["findings"]), 2)

    def test_probe_respects_min_confidence(self):
        conn = _make_conn()
        adapter = AgentToolAdapter(conn)
        result_low = adapter.probe(query="", min_confidence="low")
        result_high = adapter.probe(query="", min_confidence="high")
        self.assertLessEqual(len(result_high["findings"]), len(result_low["findings"]))


class AgentToolAdapterSearchTests(unittest.TestCase):
    def test_search_returns_notices(self):
        conn = _make_conn()
        _insert_notice(conn)
        adapter = AgentToolAdapter(conn)
        results = adapter.search(query="Laptop")
        self.assertTrue(len(results) >= 1)

    def test_search_empty_result(self):
        conn = _make_conn()
        adapter = AgentToolAdapter(conn)
        results = adapter.search(query="nonexistent")
        self.assertEqual(results, [])


class AgentToolAdapterDetailTests(unittest.TestCase):
    def test_detail_returns_notice(self):
        conn = _make_conn()
        _insert_notice(conn, ref_no="12905086")
        adapter = AgentToolAdapter(conn)
        result = adapter.detail(ref_id="12905086")
        self.assertIsNotNone(result)
        self.assertEqual(result["ref_no"], "12905086")

    def test_detail_returns_none_for_missing(self):
        conn = _make_conn()
        adapter = AgentToolAdapter(conn)
        result = adapter.detail(ref_id="NONEXISTENT")
        self.assertIsNone(result)

    def test_detail_parses_documents_json(self):
        conn = _make_conn()
        _insert_notice(conn, ref_no="12905086", documents='["doc1.pdf", "doc2.pdf"]')
        adapter = AgentToolAdapter(conn)
        result = adapter.detail(ref_id="12905086")
        self.assertEqual(result["documents"], ["doc1.pdf", "doc2.pdf"])

    def test_detail_handles_malformed_documents(self):
        conn = _make_conn()
        _insert_notice(conn, ref_no="12905086", documents="not json")
        adapter = AgentToolAdapter(conn)
        result = adapter.detail(ref_id="12905086")
        self.assertEqual(result["documents"], [])


class AgentToolAdapterAwardsTests(unittest.TestCase):
    def test_awards_returns_results(self):
        conn = _make_conn()
        _insert_award(conn)
        adapter = AgentToolAdapter(conn)
        results = adapter.awards()
        self.assertTrue(len(results) >= 1)

    def test_awards_filters_by_agency(self):
        conn = _make_conn()
        _insert_award(conn, agency="DICT")
        _insert_award(conn, ref_no="R002", agency="DepEd")
        adapter = AgentToolAdapter(conn)
        results = adapter.awards(agency="DICT")
        self.assertTrue(all(r["agency"] == "DICT" for r in results))


class AgentToolAdapterProfileTests(unittest.TestCase):
    def test_supplier_returns_stats_and_awards(self):
        conn = _make_conn()
        _insert_award(conn)
        adapter = AgentToolAdapter(conn)
        result = adapter.supplier(name="ACME")
        self.assertIn("stats", result)
        self.assertIn("awards", result)

    def test_agency_returns_stats_and_awards(self):
        conn = _make_conn()
        _insert_award(conn)
        adapter = AgentToolAdapter(conn)
        result = adapter.agency(name="DICT")
        self.assertIn("stats", result)
        self.assertIn("awards", result)


class AgentToolAdapterAnalysisTests(unittest.TestCase):
    def test_repeat_returns_results(self):
        conn = _make_conn()
        for i in range(5):
            _insert_award(conn, ref_no=f"R{i:03d}", supplier="ACME")
        adapter = AgentToolAdapter(conn)
        results = adapter.repeat(min_count=3)
        self.assertTrue(len(results) >= 1)

    def test_split_returns_results(self):
        conn = _make_conn()
        _insert_award(conn, award_amount=45000, award_date="2024-01-10")
        _insert_award(
            conn,
            ref_no="R002",
            award_amount=48000,
            award_date="2024-01-20",
            project_title="Laptop Batch 2",
        )
        adapter = AgentToolAdapter(conn)
        results = adapter.split(agency="DICT")
        self.assertIsInstance(results, list)

    def test_network_returns_competitors(self):
        conn = _make_conn()
        _insert_award(conn, agency="DICT", supplier="ACME")
        _insert_award(conn, ref_no="R002", agency="DepEd", supplier="ACME")
        _insert_award(conn, ref_no="R003", agency="DICT", supplier="BYTEWORKS")
        _insert_award(conn, ref_no="R004", agency="DepEd", supplier="BYTEWORKS")
        adapter = AgentToolAdapter(conn)
        result = adapter.network(supplier_name="ACME")
        self.assertIn("competitors", result)

    def test_overprice_returns_results(self):
        conn = _make_conn()
        _insert_notice(conn, category="IT Equipment", approved_budget=50000)
        _insert_notice(conn, ref_no="N002", category="IT Equipment", approved_budget=200000)
        adapter = AgentToolAdapter(conn)
        result = adapter.overprice(category="IT Equipment")
        self.assertIn("results", result)
        self.assertIn("threshold", result)


# ── build_tool_registry tests ──


class BuildToolRegistryTests(unittest.TestCase):
    def test_returns_tool_registry(self):
        conn = _make_conn()
        registry = build_tool_registry(conn)
        self.assertIsInstance(registry, ToolRegistry)

    def test_registry_has_all_expected_tools(self):
        conn = _make_conn()
        registry = build_tool_registry(conn)
        specs = registry.list_specs()
        names = {spec.name for spec in specs}
        expected = {
            "agency",
            "awards",
            "detail",
            "probe",
            "overprice",
            "repeat",
            "network",
            "search",
            "split",
            "supplier",
        }
        self.assertEqual(names, expected)

    def test_each_tool_has_description(self):
        conn = _make_conn()
        registry = build_tool_registry(conn)
        for spec in registry.list_specs():
            self.assertTrue(spec.description, f"Tool {spec.name} missing description")

    def test_each_tool_has_parameters(self):
        conn = _make_conn()
        registry = build_tool_registry(conn)
        for spec in registry.list_specs():
            self.assertIsInstance(spec.parameters, tuple)
            self.assertTrue(len(spec.parameters) > 0, f"Tool {spec.name} has no parameters")


# ── Provider registration tests (from providers.py) ──


class ProviderRegistrationTests(unittest.TestCase):
    def test_deterministic_provider_is_registered(self):
        from probid_probing_agent.core.provider_registry import get_provider

        provider = get_provider("deterministic")
        self.assertIsNotNone(provider)
        self.assertEqual(provider.name, "deterministic")

    def test_ai_provider_is_registered(self):
        from probid_probing_agent.core.provider_registry import get_provider

        provider = get_provider("ai")
        self.assertIsNotNone(provider)
        self.assertEqual(provider.name, "ai")

    def test_unknown_provider_returns_none(self):
        from probid_probing_agent.core.provider_registry import get_provider

        provider = get_provider("nonexistent")
        self.assertIsNone(provider)

    def test_list_providers_includes_builtins(self):
        from probid_probing_agent.core.provider_registry import list_providers

        providers = list_providers()
        self.assertIn("deterministic", providers)
        self.assertIn("ai", providers)


if __name__ == "__main__":
    unittest.main()
