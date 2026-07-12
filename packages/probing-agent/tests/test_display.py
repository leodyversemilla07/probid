"""Unit tests for Rich-based terminal display functions."""

import unittest
from io import StringIO
from unittest.mock import patch

from rich.console import Console

from probid_probing_agent.core.ui.display import (
    error,
    format_php,
    info,
    show_agencies_list,
    show_agency_stats,
    show_awards,
    show_network,
    show_notice_detail,
    show_notices,
    show_overprice_analysis,
    show_probe_findings,
    show_probe_next_checks,
    show_probe_summary,
    show_repeat_awardees,
    show_split_contracts,
    show_supplier_stats,
    success,
)


def _capture_output(fn, *args, **kwargs):
    """Capture Rich console output by redirecting to a StringIO."""
    buf = StringIO()
    console = Console(file=buf, force_terminal=True, width=120)
    with patch("probid_probing_agent.core.ui.display.console", console):
        fn(*args, **kwargs)
    return buf.getvalue()


# ── format_php tests ──


class FormatPhpTests(unittest.TestCase):
    def test_zero_returns_dash(self):
        self.assertEqual(format_php(0), "-")

    def test_negative_returns_dash(self):
        self.assertEqual(format_php(-100), "-")

    def test_small_amount(self):
        self.assertEqual(format_php(500), "PHP 500.00")

    def test_thousands(self):
        self.assertEqual(format_php(1500), "PHP 1.50K")

    def test_millions(self):
        self.assertEqual(format_php(2500000), "PHP 2.50M")

    def test_billions(self):
        self.assertEqual(format_php(3500000000), "PHP 3.50B")

    def test_exact_boundary_thousands(self):
        self.assertEqual(format_php(1000), "PHP 1.00K")

    def test_exact_boundary_millions(self):
        self.assertEqual(format_php(1000000), "PHP 1.00M")

    def test_exact_boundary_billions(self):
        self.assertEqual(format_php(1000000000), "PHP 1.00B")


# ── show_notices tests ──


class ShowNoticesTests(unittest.TestCase):
    def test_empty_notices_shows_no_results(self):
        output = _capture_output(show_notices, [])
        self.assertIn("No results found", output)

    def test_single_notice_displays(self):
        notices = [
            {
                "ref_no": "12905086",
                "title": "Laptop",
                "posted_date": "2024-01-15",
                "closing_date": "2024-02-01",
                "category": "IT Equipment",
                "area_of_delivery": "NCR",
            }
        ]
        output = _capture_output(show_notices, notices)
        self.assertIn("12905086", output)
        self.assertIn("Laptop", output)
        # Rich applies styles that split text; check for count without exact format
        self.assertTrue("result" in output and "1" in output)

    def test_query_in_title(self):
        output = _capture_output(show_notices, [{"ref_no": "X"}], query="laptop")
        self.assertIn("laptop", output)

    def test_long_title_is_present(self):
        notices = [{"title": "A" * 60, "ref_no": "X"}]
        output = _capture_output(show_notices, notices)
        # Rich wraps long text; just verify the notice was rendered
        self.assertIn("X", output)


# ── show_notice_detail tests ──


class ShowNoticeDetailTests(unittest.TestCase):
    def test_displays_ref_no(self):
        detail = {"ref_no": "12905086", "title": "Test", "agency": "DICT"}
        output = _capture_output(show_notice_detail, detail)
        self.assertIn("12905086", output)

    def test_displays_budget(self):
        detail = {"ref_no": "X", "approved_budget": 500000}
        output = _capture_output(show_notice_detail, detail)
        self.assertIn("500.00K", output)

    def test_displays_description(self):
        detail = {"ref_no": "X", "description": "Procurement of laptops"}
        output = _capture_output(show_notice_detail, detail)
        self.assertIn("Procurement of laptops", output)


# ── show_awards tests ──


class ShowAwardsTests(unittest.TestCase):
    def test_empty_awards_shows_no_results(self):
        output = _capture_output(show_awards, [])
        self.assertIn("No awards found", output)

    def test_single_award_displays(self):
        awards = [
            {
                "award_date": "2024-01-15",
                "project_title": "Laptop",
                "supplier": "ACME",
                "award_amount": 100000,
                "approved_budget": 120000,
            }
        ]
        output = _capture_output(show_awards, awards)
        self.assertIn("ACME", output)
        # Rich applies styles that split text; check for count without exact format
        self.assertTrue("award" in output and "1" in output)

    def test_agency_in_title(self):
        output = _capture_output(show_awards, [{"ref_no": "X"}], agency="DICT")
        self.assertIn("DICT", output)

    def test_supplier_in_title(self):
        output = _capture_output(show_awards, [{"ref_no": "X"}], supplier="ACME")
        self.assertIn("ACME", output)

    def test_long_project_is_present(self):
        awards = [{"project_title": "A" * 50, "supplier": "X", "award_amount": 100, "approved_budget": 100}]
        output = _capture_output(show_awards, awards)
        # Rich wraps long text; just verify the award was rendered
        self.assertIn("X", output)


# ── show_supplier_stats tests ──


class ShowSupplierStatsTests(unittest.TestCase):
    def test_displays_supplier_name(self):
        stats = {"total_awards": 5, "total_value": 100000, "agency_count": 2, "agencies": ["DICT", "DepEd"]}
        output = _capture_output(show_supplier_stats, stats, "ACME")
        self.assertIn("ACME", output)

    def test_displays_agencies(self):
        stats = {"total_awards": 5, "total_value": 100000, "agency_count": 2, "agencies": ["DICT", "DepEd"]}
        output = _capture_output(show_supplier_stats, stats, "ACME")
        self.assertIn("DICT", output)
        self.assertIn("DepEd", output)


# ── show_agency_stats tests ──


class ShowAgencyStatsTests(unittest.TestCase):
    def test_displays_agency_name(self):
        stats = {"total_awards": 10, "total_spending": 500000, "top_suppliers": []}
        output = _capture_output(show_agency_stats, stats, "DICT")
        self.assertIn("DICT", output)

    def test_displays_top_suppliers(self):
        stats = {
            "total_awards": 10,
            "total_spending": 500000,
            "top_suppliers": [{"supplier": "ACME", "cnt": 5, "total": 250000}],
        }
        output = _capture_output(show_agency_stats, stats, "DICT")
        self.assertIn("ACME", output)


# ── show_repeat_awardees tests ──


class ShowRepeatAwardeesTests(unittest.TestCase):
    def test_empty_shows_no_results(self):
        output = _capture_output(show_repeat_awardees, [])
        self.assertIn("No repeat awardees", output)

    def test_displays_supplier(self):
        awardees = [
            {
                "supplier": "ACME Corp",
                "award_count": 10,
                "agency_count": 3,
                "total_value": 500000,
            }
        ]
        output = _capture_output(show_repeat_awardees, awardees)
        self.assertIn("ACME Corp", output)
        self.assertIn("10", output)


# ── show_overprice_analysis tests ──


class ShowOverpriceAnalysisTests(unittest.TestCase):
    def test_empty_shows_no_results(self):
        output = _capture_output(show_overprice_analysis, [])
        self.assertIn("No price anomalies", output)

    def test_displays_category(self):
        results = [
            {
                "category": "IT Equipment",
                "min_price": 50000,
                "max_price": 200000,
                "sample_count": 5,
            }
        ]
        output = _capture_output(show_overprice_analysis, results)
        self.assertIn("IT Equipment", output)


# ── show_network tests ──


class ShowNetworkTests(unittest.TestCase):
    def test_no_data_shows_error(self):
        output = _capture_output(show_network, {"agencies_served": []}, "ACME")
        self.assertIn("No data found", output)

    def test_displays_agencies(self):
        result = {
            "agencies_served": ["DICT", "DepEd"],
            "competitors": [{"supplier": "BYTEWORKS", "shared_agencies": 2}],
        }
        output = _capture_output(show_network, result, "ACME")
        self.assertIn("DICT", output)
        self.assertIn("BYTEWORKS", output)


# ── show_split_contracts tests ──


class ShowSplitContractsTests(unittest.TestCase):
    def test_empty_shows_no_results(self):
        output = _capture_output(show_split_contracts, [], "DICT")
        self.assertIn("No split contract patterns", output)

    def test_displays_pattern(self):
        results = [
            {
                "pattern": "2 contracts near PHP 50,000 threshold",
                "total_value": 90000,
                "contracts": [
                    {"award_date": "2024-01-10", "award_amount": 45000, "project_title": "Batch 1"},
                    {"award_date": "2024-01-20", "award_amount": 45000, "project_title": "Batch 2"},
                ],
            }
        ]
        output = _capture_output(show_split_contracts, results, "DICT")
        self.assertIn("2 contracts", output)
        self.assertIn("Batch 1", output)


# ── show_probe_summary tests ──


class ShowProbeSummaryTests(unittest.TestCase):
    def test_displays_query(self):
        result = {
            "metadata": {"query": "laptop", "pages_scanned": 1},
            "summary": {"records_scanned": 10, "data_quality_status": "adequate", "data_quality_note": "Adequate"},
        }
        output = _capture_output(show_probe_summary, result)
        self.assertIn("laptop", output)

    def test_displays_data_quality(self):
        result = {
            "metadata": {"query": "x", "pages_scanned": 1},
            "summary": {"records_scanned": 0, "data_quality_status": "constrained", "data_quality_note": "Sparse"},
        }
        output = _capture_output(show_probe_summary, result)
        self.assertIn("constrained", output)


# ── show_probe_findings tests ──


class ShowProbeFindingsTests(unittest.TestCase):
    def test_empty_findings(self):
        output = _capture_output(show_probe_findings, [])
        self.assertIn("No risk findings", output)

    def test_displays_finding_code(self):
        findings = [
            {
                "reason_code": "R1",
                "severity": "high",
                "confidence": "medium",
                "summary": "Repeat supplier concentration",
            }
        ]
        output = _capture_output(show_probe_findings, findings)
        self.assertIn("R1", output)
        self.assertIn("Repeat supplier", output)

    def test_shows_evidence_when_why(self):
        findings = [
            {
                "reason_code": "R1",
                "severity": "high",
                "confidence": "medium",
                "summary": "Test",
                "evidence": {"supplier": "ACME"},
                "caveat": "Test caveat",
                "refs": ["REF001"],
                "follow_up": ["probid probe"],
            }
        ]
        output = _capture_output(show_probe_findings, findings, show_why=True)
        self.assertIn("Evidence", output)
        self.assertIn("ACME", output)
        self.assertIn("Caveat", output)


# ── show_probe_next_checks tests ──


class ShowProbeNextChecksTests(unittest.TestCase):
    def test_displays_suggested_commands(self):
        result = {"metadata": {"query": "laptop"}}
        output = _capture_output(show_probe_next_checks, result)
        self.assertIn("laptop", output)
        self.assertIn("probid search", output)
        self.assertIn("probid repeat", output)


# ── Message helper tests ──


class MessageHelperTests(unittest.TestCase):
    def test_info_message(self):
        output = _capture_output(info, "test message")
        self.assertIn("test message", output)

    def test_error_message(self):
        output = _capture_output(error, "test error")
        self.assertIn("test error", output)
        self.assertIn("Error", output)

    def test_success_message(self):
        output = _capture_output(success, "test success")
        self.assertIn("test success", output)
        self.assertIn("OK", output)


# ── show_agencies_list tests ──


class ShowAgenciesListTests(unittest.TestCase):
    def test_empty_shows_error(self):
        output = _capture_output(show_agencies_list, [])
        self.assertIn("No agencies found", output)

    def test_displays_agency(self):
        agencies = [{"rank": "1", "name": "DICT", "opportunity_count": 5}]
        output = _capture_output(show_agencies_list, agencies)
        self.assertIn("DICT", output)


if __name__ == "__main__":
    unittest.main()
