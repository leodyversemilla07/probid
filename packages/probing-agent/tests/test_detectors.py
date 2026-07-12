"""Unit tests for the analysis engine — detectors, heuristics, and probe findings."""

import sqlite3
import unittest

from probid_probing_agent.core.analysis.detectors import (
    _build_finding,
    _confidence_rank,
    _group_by_title_similarity,
    analyze_probe_findings,
    detect_split_contracts,
    find_price_anomalies,
    find_repeat_awardees,
    network_analysis,
)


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


def _insert_award(conn, **overrides):
    defaults = {
        "ref_no": "REF001",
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


# ── find_repeat_awardees tests ──


class FindRepeatAwardeesTests(unittest.TestCase):
    def test_finds_suppliers_above_min_count(self):
        conn = _make_conn()
        for i in range(5):
            _insert_award(conn, ref_no=f"R{i:03d}", supplier="ACME Corp")
        _insert_award(conn, ref_no="R999", supplier="One Time Corp")
        results = find_repeat_awardees(conn, min_count=3)
        self.assertEqual(len(results), 1)
        self.assertEqual(results[0]["supplier"], "ACME Corp")
        self.assertEqual(results[0]["award_count"], 5)

    def test_groups_by_supplier_case_insensitive(self):
        conn = _make_conn()
        _insert_award(conn, ref_no="R001", supplier="acme corp")
        _insert_award(conn, ref_no="R002", supplier="ACME CORP")
        _insert_award(conn, ref_no="R003", supplier="Acme Corp")
        results = find_repeat_awardees(conn, min_count=2)
        self.assertEqual(len(results), 1)
        self.assertEqual(results[0]["award_count"], 3)

    def test_counts_distinct_agencies(self):
        conn = _make_conn()
        _insert_award(conn, ref_no="R001", supplier="ACME", agency="DICT")
        _insert_award(conn, ref_no="R002", supplier="ACME", agency="DepEd")
        _insert_award(conn, ref_no="R003", supplier="ACME", agency="DOH")
        results = find_repeat_awardees(conn, min_count=2)
        self.assertEqual(results[0]["agency_count"], 3)

    def test_sums_total_value(self):
        conn = _make_conn()
        _insert_award(conn, ref_no="R001", supplier="ACME", award_amount=100000)
        _insert_award(conn, ref_no="R002", supplier="ACME", award_amount=200000)
        results = find_repeat_awardees(conn, min_count=2)
        self.assertEqual(results[0]["total_value"], 300000)

    def test_empty_table_returns_empty(self):
        conn = _make_conn()
        results = find_repeat_awardees(conn, min_count=3)
        self.assertEqual(results, [])

    def test_excludes_empty_supplier(self):
        conn = _make_conn()
        _insert_award(conn, ref_no="R001", supplier="")
        _insert_award(conn, ref_no="R002", supplier="")
        results = find_repeat_awardees(conn, min_count=1)
        self.assertEqual(results, [])


# ── find_price_anomalies tests ──


class FindPriceAnomaliesTests(unittest.TestCase):
    def test_finds_categories_with_wide_spread(self):
        conn = _make_conn()
        _insert_notice(conn, ref_no="N001", category="IT Equipment", approved_budget=50000)
        _insert_notice(conn, ref_no="N002", category="IT Equipment", approved_budget=200000)
        _insert_notice(conn, ref_no="N003", category="IT Equipment", approved_budget=500000)
        results = find_price_anomalies(conn)
        self.assertTrue(len(results) >= 1)
        self.assertEqual(results[0]["category"], "IT Equipment")

    def test_filters_by_category_query(self):
        conn = _make_conn()
        _insert_notice(conn, ref_no="N001", category="IT Equipment", approved_budget=50000)
        _insert_notice(conn, ref_no="N002", category="IT Equipment", approved_budget=200000)
        _insert_notice(conn, ref_no="N003", category="Office Supplies", approved_budget=1000)
        results = find_price_anomalies(conn, category="IT Equipment")
        self.assertTrue(all("IT" in r["category"] for r in results))

    def test_requires_minimum_samples(self):
        conn = _make_conn()
        _insert_notice(conn, ref_no="N001", category="Rare Item", approved_budget=50000)
        results = find_price_anomalies(conn)
        # Only 1 sample, should be filtered out by HAVING sample_count >= 2
        self.assertEqual(len(results), 0)

    def test_excludes_zero_budget(self):
        conn = _make_conn()
        _insert_notice(conn, ref_no="N001", category="IT", approved_budget=0)
        _insert_notice(conn, ref_no="N002", category="IT", approved_budget=100000)
        results = find_price_anomalies(conn)
        # Only 1 sample with budget > 0
        self.assertEqual(len(results), 0)

    def test_empty_table_returns_empty(self):
        conn = _make_conn()
        results = find_price_anomalies(conn)
        self.assertEqual(results, [])


# ── detect_split_contracts tests ──


class DetectSplitContractsTests(unittest.TestCase):
    def test_detects_similar_contracts_near_threshold(self):
        conn = _make_conn()
        # Two contracts near 50K threshold (70% of 50K = 35K)
        _insert_award(
            conn,
            ref_no="R001",
            agency="DICT",
            project_title="Laptop Purchase Batch 1",
            award_amount=45000,
            award_date="2024-01-10",
        )
        _insert_award(
            conn,
            ref_no="R002",
            agency="DICT",
            project_title="Laptop Purchase Batch 2",
            award_amount=48000,
            award_date="2024-01-20",
        )
        results = detect_split_contracts(conn, "DICT", max_gap_days=30)
        self.assertTrue(len(results) >= 1)
        self.assertIn("contracts", results[0])

    def test_ignores_contracts_far_apart(self):
        conn = _make_conn()
        _insert_award(
            conn,
            ref_no="R001",
            agency="DICT",
            project_title="Laptop Purchase",
            award_amount=45000,
            award_date="2024-01-10",
        )
        _insert_award(
            conn,
            ref_no="R002",
            agency="DICT",
            project_title="Laptop Purchase",
            award_amount=48000,
            award_date="2024-06-10",  # 5 months apart
        )
        results = detect_split_contracts(conn, "DICT", max_gap_days=30)
        self.assertEqual(len(results), 0)

    def test_ignores_different_agencies(self):
        conn = _make_conn()
        _insert_award(
            conn,
            ref_no="R001",
            agency="DICT",
            project_title="Laptop Purchase",
            award_amount=45000,
            award_date="2024-01-10",
        )
        _insert_award(
            conn,
            ref_no="R002",
            agency="DepEd",
            project_title="Laptop Purchase",
            award_amount=48000,
            award_date="2024-01-20",
        )
        results = detect_split_contracts(conn, "DICT", max_gap_days=30)
        self.assertEqual(len(results), 0)

    def test_filters_by_query(self):
        conn = _make_conn()
        _insert_award(
            conn,
            ref_no="R001",
            agency="DICT",
            project_title="Server Purchase",
            award_amount=45000,
            award_date="2024-01-10",
        )
        _insert_award(
            conn,
            ref_no="R002",
            agency="DICT",
            project_title="Server Purchase",
            award_amount=48000,
            award_date="2024-01-20",
        )
        results_with_query = detect_split_contracts(conn, "DICT", query="Server")
        results_without = detect_split_contracts(conn, "DICT", query="Laptop")
        self.assertTrue(len(results_with_query) >= len(results_without))

    def test_empty_agency_returns_empty(self):
        conn = _make_conn()
        _insert_award(conn, ref_no="R001", agency="DICT", award_amount=45000)
        results = detect_split_contracts(conn, "NONEXISTENT")
        self.assertEqual(len(results), 0)


# ── _group_by_title_similarity tests ──


class GroupByTitleSimilarityTests(unittest.TestCase):
    def test_groups_similar_titles(self):
        awards = [
            {"project_title": "LAPTOP PURCHASE BATCH 1"},
            {"project_title": "LAPTOP PURCHASE BATCH 2"},
            {"project_title": "OFFICE CHAIRS"},
        ]
        groups = _group_by_title_similarity(awards, min_overlap=0.5)
        self.assertEqual(len(groups), 2)

    def test_untitled_awards_group_together(self):
        awards = [
            {"project_title": ""},
            {"project_title": ""},
        ]
        groups = _group_by_title_similarity(awards)
        self.assertIn("__untitled__", groups)
        self.assertEqual(len(groups["__untitled__"]), 2)

    def test_single_word_titles(self):
        awards = [
            {"project_title": "LAPTOP"},
            {"project_title": "LAPTOP"},
            {"project_title": "DESKTOP"},
        ]
        groups = _group_by_title_similarity(awards)
        self.assertEqual(len(groups), 2)


# ── network_analysis tests ──


class NetworkAnalysisTests(unittest.TestCase):
    def test_finds_competitors_across_agencies(self):
        conn = _make_conn()
        _insert_award(conn, ref_no="R001", agency="DICT", supplier="ACME")
        _insert_award(conn, ref_no="R002", agency="DepEd", supplier="ACME")
        _insert_award(conn, ref_no="R003", agency="DICT", supplier="BYTEWORKS")
        _insert_award(conn, ref_no="R004", agency="DepEd", supplier="BYTEWORKS")
        result = network_analysis(conn, "ACME")
        self.assertIn("ACME", result["supplier"])
        self.assertEqual(len(result["agencies_served"]), 2)
        self.assertTrue(len(result["competitors"]) >= 1)
        self.assertEqual(result["competitors"][0]["supplier"], "BYTEWORKS")

    def test_no_agencies_returns_empty_connections(self):
        conn = _make_conn()
        result = network_analysis(conn, "NONEXISTENT")
        self.assertEqual(result["connections"], [])

    def test_competitors_shared_agencies_threshold(self):
        conn = _make_conn()
        # BYTEWORKS only shares 1 agency with ACME — should not be a competitor
        _insert_award(conn, ref_no="R001", agency="DICT", supplier="ACME")
        _insert_award(conn, ref_no="R002", agency="DICT", supplier="BYTEWORKS")
        _insert_award(conn, ref_no="R003", agency="DepEd", supplier="ACME")
        result = network_analysis(conn, "ACME")
        # BYTEWORKS only in DICT, ACME in DICT+DepEd — shared=1, below threshold of 2
        bw_competitors = [c for c in result["competitors"] if c["supplier"] == "BYTEWORKS"]
        self.assertEqual(len(bw_competitors), 0)


# ── _build_finding tests ──


class BuildFindingTests(unittest.TestCase):
    def test_builds_complete_finding(self):
        finding = _build_finding(
            code="R1",
            title="Test Finding",
            severity="high",
            confidence="medium",
            summary="Test summary",
            evidence={"key": "value"},
            caveat="Test caveat",
            refs=["REF001"],
            follow_up=["probid probe"],
        )
        self.assertEqual(finding["reason_code"], "R1")
        self.assertEqual(finding["severity"], "high")
        self.assertEqual(finding["confidence"], "medium")
        self.assertEqual(finding["refs"], ["REF001"])
        self.assertEqual(finding["follow_up"], ["probid probe"])

    def test_defaults_empty_refs_and_followup(self):
        finding = _build_finding(
            code="R1",
            title="Test",
            severity="low",
            confidence="low",
            summary="Summary",
            evidence={},
            caveat="Caveat",
        )
        self.assertEqual(finding["refs"], [])
        self.assertEqual(finding["follow_up"], [])


# ── _confidence_rank tests ──


class ConfidenceRankTests(unittest.TestCase):
    def test_high_is_3(self):
        self.assertEqual(_confidence_rank("high"), 3)

    def test_medium_is_2(self):
        self.assertEqual(_confidence_rank("medium"), 2)

    def test_low_is_1(self):
        self.assertEqual(_confidence_rank("low"), 1)

    def test_unknown_defaults_to_1(self):
        self.assertEqual(_confidence_rank("unknown"), 1)


# ── analyze_probe_findings tests ──


class AnalyzeProbeFindingsTests(unittest.TestCase):
    def test_returns_metadata_and_summary(self):
        conn = _make_conn()
        result = analyze_probe_findings(conn, query="laptop")
        self.assertIn("metadata", result)
        self.assertIn("summary", result)
        self.assertIn("findings", result)
        self.assertIn("risk_map", result)
        self.assertEqual(result["metadata"]["query"], "laptop")

    def test_data_quality_constrained_when_sparse(self):
        conn = _make_conn()
        result = analyze_probe_findings(conn)
        self.assertEqual(result["summary"]["data_quality_status"], "constrained")

    def test_data_quality_adequate_when_rich(self):
        conn = _make_conn()
        for i in range(20):
            _insert_notice(conn, ref_no=f"N{i:03d}", category="IT Equipment", approved_budget=100000 + i * 1000)
        for i in range(20):
            _insert_award(conn, ref_no=f"R{i:03d}", supplier=f"SUPPLIER_{i % 5}")
        result = analyze_probe_findings(conn)
        self.assertEqual(result["summary"]["data_quality_status"], "adequate")

    def test_r7_finding_for_sparse_data(self):
        conn = _make_conn()
        result = analyze_probe_findings(conn)
        r7_findings = [f for f in result["findings"] if f.get("reason_code") == "R7"]
        self.assertTrue(len(r7_findings) >= 1)

    def test_r1_finding_for_repeat_supplier(self):
        conn = _make_conn()
        for i in range(5):
            _insert_award(conn, ref_no=f"R{i:03d}", supplier="ACME Corp", agency="DICT")
        result = analyze_probe_findings(conn, query="ACME")
        r1_findings = [f for f in result["findings"] if f.get("reason_code") == "R1"]
        self.assertTrue(len(r1_findings) >= 1)

    def test_r8_always_present(self):
        conn = _make_conn()
        result = analyze_probe_findings(conn)
        r8_findings = [f for f in result["findings"] if f.get("reason_code") == "R8"]
        self.assertEqual(len(r8_findings), 1)

    def test_min_confidence_filter(self):
        conn = _make_conn()
        for i in range(5):
            _insert_award(conn, ref_no=f"R{i:03d}", supplier="ACME Corp", agency="DICT")
        result_low = analyze_probe_findings(conn, min_confidence="low")
        result_high = analyze_probe_findings(conn, min_confidence="high")
        # High confidence filter should return fewer or equal findings
        self.assertLessEqual(len(result_high["findings"]), len(result_low["findings"]))

    def test_max_findings_limit(self):
        conn = _make_conn()
        for i in range(10):
            _insert_award(conn, ref_no=f"R{i:03d}", supplier=f"SUPPLIER_{i}", agency="DICT")
        result = analyze_probe_findings(conn, max_findings=3)
        self.assertLessEqual(len(result["findings"]), 3)

    def test_filters_by_agency(self):
        conn = _make_conn()
        _insert_award(conn, ref_no="R001", agency="DICT", supplier="ACME")
        _insert_award(conn, ref_no="R002", agency="DepEd", supplier="BYTEWORKS")
        result = analyze_probe_findings(conn, agency="DICT")
        # Should only include DICT-related findings
        self.assertEqual(result["summary"]["records_scanned"], 1)

    def test_risk_map_counts_reason_codes(self):
        conn = _make_conn()
        for i in range(5):
            _insert_award(conn, ref_no=f"R{i:03d}", supplier="ACME Corp", agency="DICT")
        result = analyze_probe_findings(conn)
        self.assertIsInstance(result["risk_map"], dict)
        # R8 should always be present
        self.assertIn("R8", result["risk_map"])
        # R1 should be present with 5 awards from same supplier
        self.assertIn("R1", result["risk_map"])


if __name__ == "__main__":
    unittest.main()
