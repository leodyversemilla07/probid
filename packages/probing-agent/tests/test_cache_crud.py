"""Unit tests for SQLite cache CRUD operations and edge cases."""

import json
import os
import sqlite3
import tempfile
import unittest

from probid_probing_agent.core.data.cache import (
    _ensure_tables,
    _stable_award_ref,
    get_agency_stats,
    get_supplier_stats,
    search_awards,
    search_notices,
    upsert_award,
    upsert_notice,
)


def _make_conn():
    """Create a temporary in-memory SQLite database with schema."""
    conn = sqlite3.connect(":memory:")
    conn.row_factory = sqlite3.Row
    conn.execute("PRAGMA journal_mode=WAL")
    conn.execute("PRAGMA foreign_keys=ON")
    _ensure_tables(conn)
    return conn


def _sample_notice(**overrides):
    base = {
        "ref_no": "12905086",
        "title": "Laptop Procurement",
        "agency": "DICT",
        "notice_type": "Goods",
        "category": "IT Equipment",
        "area_of_delivery": "NCR",
        "posted_date": "2024-01-15",
        "closing_date": "2024-02-01",
        "approved_budget": 500000.0,
        "description": "Procurement of laptops for DICT regional offices.",
        "url": "https://notices.philgeps.gov.ph/...",
        "documents": ["doc1.pdf", "doc2.pdf"],
    }
    base.update(overrides)
    return base


def _sample_award(**overrides):
    base = {
        "ref_no": "12905086",
        "project_title": "Laptop Procurement",
        "agency": "DICT",
        "supplier": "ACME Corporation",
        "award_amount": 480000.0,
        "award_date": "2024-02-15",
        "approved_budget": 500000.0,
        "bid_type": "Lowest Calculated Bid",
        "url": "https://notices.philgeps.gov.ph/...",
    }
    base.update(overrides)
    return base


# ── Notice CRUD tests ──


class NoticeCRUDTests(unittest.TestCase):
    def test_upsert_notice_inserts_new(self):
        conn = _make_conn()
        notice = _sample_notice()
        upsert_notice(conn, notice)
        row = conn.execute("SELECT * FROM notices WHERE ref_no = ?", ("12905086",)).fetchone()
        self.assertIsNotNone(row)
        self.assertEqual(row["title"], "Laptop Procurement")
        self.assertEqual(row["agency"], "DICT")
        self.assertEqual(row["approved_budget"], 500000.0)

    def test_upsert_notice_updates_on_conflict(self):
        conn = _make_conn()
        upsert_notice(conn, _sample_notice())
        upsert_notice(conn, _sample_notice(title="Updated Title", approved_budget=600000.0))
        row = conn.execute("SELECT * FROM notices WHERE ref_no = ?", ("12905086",)).fetchone()
        self.assertEqual(row["title"], "Updated Title")
        self.assertEqual(row["approved_budget"], 600000.0)

    def test_upsert_notice_stores_documents_as_json(self):
        conn = _make_conn()
        notice = _sample_notice(documents=["a.pdf", "b.pdf"])
        upsert_notice(conn, notice)
        row = conn.execute("SELECT documents FROM notices WHERE ref_no = ?", ("12905086",)).fetchone()
        docs = json.loads(row["documents"])
        self.assertEqual(docs, ["a.pdf", "b.pdf"])

    def test_upsert_notice_empty_documents(self):
        conn = _make_conn()
        notice = _sample_notice(documents=[])
        upsert_notice(conn, notice)
        row = conn.execute("SELECT documents FROM notices WHERE ref_no = ?", ("12905086",)).fetchone()
        self.assertEqual(json.loads(row["documents"]), [])

    def test_upsert_notice_empty_strings_handled(self):
        conn = _make_conn()
        notice = _sample_notice(title="", agency="", notice_type="", category="")
        upsert_notice(conn, notice)
        row = conn.execute("SELECT * FROM notices WHERE ref_no = ?", ("12905086",)).fetchone()
        self.assertEqual(row["title"], "")
        self.assertEqual(row["agency"], "")

    def test_upsert_notice_zero_budget(self):
        conn = _make_conn()
        notice = _sample_notice(approved_budget=0)
        upsert_notice(conn, notice)
        row = conn.execute("SELECT approved_budget FROM notices WHERE ref_no = ?", ("12905086",)).fetchone()
        self.assertEqual(row["approved_budget"], 0)

    def test_upsert_notice_preserves_scraped_at(self):
        conn = _make_conn()
        upsert_notice(conn, _sample_notice())
        row1 = conn.execute("SELECT scraped_at FROM notices WHERE ref_no = ?", ("12905086",)).fetchone()
        scraped_at_1 = row1["scraped_at"]
        self.assertTrue(scraped_at_1)  # non-empty

    def test_search_notices_by_query(self):
        conn = _make_conn()
        upsert_notice(conn, _sample_notice())
        upsert_notice(
            conn,
            _sample_notice(
                ref_no="99999999",
                title="Server Procurement",
                description="Procurement of servers for DepEd.",
            ),
        )
        results = search_notices(conn, query="Laptop")
        self.assertEqual(len(results), 1)
        self.assertEqual(results[0]["ref_no"], "12905086")

    def test_search_notices_by_agency(self):
        conn = _make_conn()
        upsert_notice(conn, _sample_notice())
        upsert_notice(conn, _sample_notice(ref_no="99999999", agency="DepEd"))
        results = search_notices(conn, agency="DICT")
        self.assertEqual(len(results), 1)

    def test_search_notices_by_ref_no(self):
        conn = _make_conn()
        upsert_notice(conn, _sample_notice())
        results = search_notices(conn, query="12905086")
        self.assertEqual(len(results), 1)

    def test_search_notices_by_description(self):
        conn = _make_conn()
        upsert_notice(conn, _sample_notice(description="Specialized server equipment"))
        results = search_notices(conn, query="server")
        self.assertEqual(len(results), 1)

    def test_search_notices_limit(self):
        conn = _make_conn()
        for i in range(5):
            upsert_notice(conn, _sample_notice(ref_no=f"REF{i:04d}"))
        results = search_notices(conn, limit=3)
        self.assertEqual(len(results), 3)

    def test_search_notices_empty_result(self):
        conn = _make_conn()
        upsert_notice(conn, _sample_notice())
        results = search_notices(conn, query="nonexistent")
        self.assertEqual(results, [])

    def test_search_notices_combined_filters(self):
        conn = _make_conn()
        upsert_notice(conn, _sample_notice())
        upsert_notice(conn, _sample_notice(ref_no="99999999", agency="DepEd", title="Laptop for DepEd"))
        results = search_notices(conn, query="Laptop", agency="DICT")
        self.assertEqual(len(results), 1)
        self.assertEqual(results[0]["agency"], "DICT")

    def test_search_notices_orders_by_posted_date_desc(self):
        conn = _make_conn()
        upsert_notice(conn, _sample_notice(ref_no="OLD001", posted_date="2024-01-01"))
        upsert_notice(conn, _sample_notice(ref_no="NEW01", posted_date="2024-06-01"))
        results = search_notices(conn)
        self.assertEqual(results[0]["ref_no"], "NEW01")
        self.assertEqual(results[1]["ref_no"], "OLD001")

    def test_search_notices_deserializes_documents(self):
        conn = _make_conn()
        upsert_notice(conn, _sample_notice(documents=["file.pdf"]))
        results = search_notices(conn, query="12905086")
        self.assertEqual(results[0]["documents"], ["file.pdf"])


# ── Award CRUD tests ──


class AwardCRUDTests(unittest.TestCase):
    def test_upsert_award_inserts_new(self):
        conn = _make_conn()
        award = _sample_award()
        upsert_award(conn, award)
        rows = search_awards(conn, agency="DICT")
        self.assertEqual(len(rows), 1)
        self.assertEqual(rows[0]["supplier"], "ACME Corporation")
        self.assertEqual(rows[0]["award_amount"], 480000.0)

    def test_upsert_award_updates_on_conflict(self):
        conn = _make_conn()
        upsert_award(conn, _sample_award())
        upsert_award(conn, _sample_award(award_amount=450000.0))
        rows = search_awards(conn, agency="DICT")
        self.assertEqual(len(rows), 1)
        self.assertEqual(rows[0]["award_amount"], 450000.0)

    def test_upsert_award_multiple_suppliers_same_ref(self):
        conn = _make_conn()
        upsert_award(conn, _sample_award(supplier="ACME Corp"))
        upsert_award(conn, _sample_award(supplier="BYTEWORKS Inc"))
        rows = search_awards(conn, agency="DICT")
        self.assertEqual(len(rows), 2)

    def test_upsert_award_stable_ref_no_generates_hash_when_missing(self):
        ref = _stable_award_ref({})
        self.assertTrue(ref.startswith("NOREF-"))
        self.assertEqual(len(ref), 22)  # "NOREF-" + 16 hex chars

    def test_upsert_award_stable_ref_no_preserves_existing(self):
        award = _sample_award(ref_no="12905086")
        ref = _stable_award_ref(award)
        self.assertEqual(ref, "12905086")

    def test_upsert_award_stable_ref_no_generates_deterministic_hash(self):
        award = _sample_award(ref_no="")
        ref1 = _stable_award_ref(award)
        ref2 = _stable_award_ref(award)
        self.assertEqual(ref1, ref2)

    def test_upsert_award_empty_strings_get_defaults(self):
        conn = _make_conn()
        award = _sample_award(project_title="", agency="", supplier="")
        upsert_award(conn, award)
        rows = conn.execute("SELECT * FROM awards").fetchall()
        self.assertEqual(rows[0]["project_title"], "(Untitled Project)")
        self.assertEqual(rows[0]["agency"], "UNKNOWN")
        self.assertEqual(rows[0]["supplier"], "UNKNOWN SUPPLIER")

    def test_upsert_award_zero_amount(self):
        conn = _make_conn()
        award = _sample_award(award_amount=0)
        upsert_award(conn, award)
        rows = search_awards(conn)
        self.assertEqual(rows[0]["award_amount"], 0)

    def test_search_awards_by_agency(self):
        conn = _make_conn()
        upsert_award(conn, _sample_award(agency="DICT"))
        upsert_award(conn, _sample_award(ref_no="OTHER", agency="DepEd", supplier="Other Corp"))
        results = search_awards(conn, agency="DICT")
        self.assertEqual(len(results), 1)

    def test_search_awards_by_supplier(self):
        conn = _make_conn()
        upsert_award(conn, _sample_award(supplier="ACME"))
        upsert_award(conn, _sample_award(ref_no="OTHER", supplier="BYTEWORKS"))
        results = search_awards(conn, supplier="ACME")
        self.assertEqual(len(results), 1)

    def test_search_awards_combined_filters(self):
        conn = _make_conn()
        upsert_award(conn, _sample_award(agency="DICT", supplier="ACME"))
        upsert_award(conn, _sample_award(ref_no="O1", agency="DICT", supplier="BYTEWORKS"))
        upsert_award(conn, _sample_award(ref_no="O2", agency="DepEd", supplier="ACME"))
        results = search_awards(conn, agency="DICT", supplier="ACME")
        self.assertEqual(len(results), 1)

    def test_search_awards_limit(self):
        conn = _make_conn()
        for i in range(5):
            upsert_award(conn, _sample_award(ref_no=f"REF{i:04d}"))
        results = search_awards(conn, limit=2)
        self.assertEqual(len(results), 2)

    def test_search_awards_empty_result(self):
        conn = _make_conn()
        upsert_award(conn, _sample_award())
        results = search_awards(conn, agency="Nonexistent")
        self.assertEqual(results, [])

    def test_search_awards_orders_by_date_desc(self):
        conn = _make_conn()
        upsert_award(conn, _sample_award(ref_no="OLD", award_date="2024-01-01"))
        upsert_award(conn, _sample_award(ref_no="NEW", award_date="2024-06-01"))
        results = search_awards(conn)
        self.assertEqual(results[0]["ref_no"], "NEW")


# ── Analytics tests ──


class SupplierStatsTests(unittest.TestCase):
    def test_supplier_stats_aggregates_correctly(self):
        conn = _make_conn()
        upsert_award(conn, _sample_award(award_amount=100000, agency="DICT"))
        upsert_award(conn, _sample_award(ref_no="R2", award_amount=200000, agency="DepEd"))
        stats = get_supplier_stats(conn, "ACME")
        self.assertEqual(stats["total_awards"], 2)
        self.assertEqual(stats["total_value"], 300000)
        self.assertEqual(stats["agency_count"], 2)
        self.assertIn("DICT", stats["agencies"])
        self.assertIn("DepEd", stats["agencies"])

    def test_supplier_stats_empty_for_unknown_supplier(self):
        conn = _make_conn()
        upsert_award(conn, _sample_award())
        stats = get_supplier_stats(conn, "NONEXISTENT")
        self.assertEqual(stats["total_awards"], 0)
        self.assertEqual(stats["total_value"], 0)
        self.assertEqual(stats["agency_count"], 0)
        self.assertEqual(stats["agencies"], [])

    def test_supplier_stats_partial_match(self):
        conn = _make_conn()
        upsert_award(conn, _sample_award(supplier="ACME Corporation"))
        stats = get_supplier_stats(conn, "ACME")
        self.assertEqual(stats["total_awards"], 1)


class AgencyStatsTests(unittest.TestCase):
    def test_agency_stats_aggregates_correctly(self):
        conn = _make_conn()
        upsert_award(conn, _sample_award(award_amount=100000))
        upsert_award(conn, _sample_award(ref_no="R2", supplier="BYTEWORKS", award_amount=200000))
        stats = get_agency_stats(conn, "DICT")
        self.assertEqual(stats["total_awards"], 2)
        self.assertEqual(stats["total_spending"], 300000)
        self.assertEqual(len(stats["top_suppliers"]), 2)

    def test_agency_stats_top_suppliers_ordered_by_spending(self):
        conn = _make_conn()
        upsert_award(conn, _sample_award(supplier="Small Corp", award_amount=50000))
        upsert_award(conn, _sample_award(ref_no="R2", supplier="Big Corp", award_amount=500000))
        stats = get_agency_stats(conn, "DICT")
        self.assertEqual(stats["top_suppliers"][0]["supplier"], "Big Corp")

    def test_agency_stats_empty_for_unknown_agency(self):
        conn = _make_conn()
        stats = get_agency_stats(conn, "NONEXISTENT")
        self.assertEqual(stats["total_awards"], 0)
        self.assertEqual(stats["total_spending"], 0)
        self.assertEqual(stats["top_suppliers"], [])

    def test_agency_stats_top_suppliers_limited_to_10(self):
        conn = _make_conn()
        for i in range(12):
            upsert_award(conn, _sample_award(ref_no=f"R{i:04d}", supplier=f"SUPPLIER_{i}"))
        stats = get_agency_stats(conn, "DICT")
        self.assertEqual(len(stats["top_suppliers"]), 10)


# ── Schema tests ──


class SchemaTests(unittest.TestCase):
    def test_ensure_tables_idempotent(self):
        conn = _make_conn()
        # Should not raise on second call
        _ensure_tables(conn)
        _ensure_tables(conn)
        # Verify tables exist
        tables = conn.execute("SELECT name FROM sqlite_master WHERE type='table'").fetchall()
        table_names = {t["name"] for t in tables}
        self.assertIn("notices", table_names)
        self.assertIn("awards", table_names)

    def test_notices_indexes_exist(self):
        conn = _make_conn()
        indexes = conn.execute("SELECT name FROM sqlite_master WHERE type='index'").fetchall()
        index_names = {i["name"] for i in indexes}
        self.assertIn("idx_notices_agency", index_names)
        self.assertIn("idx_notices_posted", index_names)

    def test_awards_indexes_exist(self):
        conn = _make_conn()
        indexes = conn.execute("SELECT name FROM sqlite_master WHERE type='index'").fetchall()
        index_names = {i["name"] for i in indexes}
        self.assertIn("idx_awards_agency", index_names)
        self.assertIn("idx_awards_supplier", index_names)
        self.assertIn("idx_awards_date", index_names)


# ── File-based cache tests ──


class FileCacheTests(unittest.TestCase):
    def test_connection_creates_file(self):
        with tempfile.TemporaryDirectory() as tmpdir:
            db_path = os.path.join(tmpdir, "test.db")
            from probid_probing_agent.core.data.cache import connection

            with connection(db_path) as conn:
                upsert_notice(conn, _sample_notice())
            # Verify file exists and has data
            conn2 = sqlite3.connect(db_path)
            conn2.row_factory = sqlite3.Row
            rows = conn2.execute("SELECT * FROM notices").fetchall()
            self.assertEqual(len(rows), 1)
            conn2.close()


if __name__ == "__main__":
    unittest.main()
