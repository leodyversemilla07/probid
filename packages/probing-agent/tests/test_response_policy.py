"""Unit tests for ProcurementResponsePolicy enrichment methods."""

import unittest

from probid_probing_agent.core.response_policy import ProcurementResponsePolicy


def _base_envelope():
    return {
        "intent": "probe",
        "query": "laptop",
        "assumptions": [],
        "evidence": [],
        "findings": [],
        "caveats": [],
        "next_actions": [],
        "tool_trace": [],
    }


class ResponsePolicyAssumptionsTests(unittest.TestCase):
    def test_assumptions_returns_two_defaults(self):
        policy = ProcurementResponsePolicy()
        assumptions = policy.assumptions()
        self.assertEqual(len(assumptions), 2)
        self.assertIn("local cache", assumptions[0].lower())
        self.assertIn("triage signals", assumptions[1].lower())


class ResponsePolicyToolTraceTests(unittest.TestCase):
    def test_enrich_tool_trace_adds_execution_counts(self):
        policy = ProcurementResponsePolicy()
        envelope = _base_envelope()
        tool_trace = [
            {"tool": "awards", "status": "success"},
            {"tool": "probe", "status": "success"},
        ]
        policy.enrich(envelope, {"payload": None, "query": "laptop", "tool_trace": tool_trace})
        self.assertIn("steps_executed=2", envelope["evidence"])
        self.assertIn("tools_executed=awards,probe", envelope["evidence"])

    def test_enrich_tool_trace_records_failed_tool_as_caveat(self):
        policy = ProcurementResponsePolicy()
        envelope = _base_envelope()
        tool_trace = [
            {"tool": "search", "status": "error", "error": "timeout"},
        ]
        policy.enrich(envelope, {"payload": None, "query": "laptop", "tool_trace": tool_trace})
        self.assertTrue(
            any("search" in c and "timeout" in c for c in envelope["caveats"]),
            f"Expected timeout caveat, got: {envelope['caveats']}",
        )

    def test_enrich_tool_trace_empty_trace_no_op(self):
        policy = ProcurementResponsePolicy()
        envelope = _base_envelope()
        policy.enrich(envelope, {"payload": None, "query": "laptop", "tool_trace": []})
        self.assertEqual(envelope["evidence"], [])
        self.assertEqual(envelope["caveats"], [])


class ResponsePolicyStepPayloadTests(unittest.TestCase):
    def test_enrich_awards_payload_adds_row_and_entity_counts(self):
        policy = ProcurementResponsePolicy()
        envelope = _base_envelope()
        tool_trace = [
            {
                "tool": "awards",
                "status": "success",
                "payload": [
                    {"agency": "DICT", "supplier": "ACME"},
                    {"agency": "DICT", "supplier": "BYTEWORKS"},
                    {"agency": "DepEd", "supplier": "ACME"},
                ],
            }
        ]
        policy.enrich(envelope, {"payload": None, "query": "laptop", "tool_trace": tool_trace})
        self.assertIn("awards_rows=3", envelope["evidence"])
        self.assertIn("awards_agencies=2", envelope["evidence"])
        self.assertIn("awards_suppliers=2", envelope["evidence"])

    def test_enrich_search_payload_adds_row_count(self):
        policy = ProcurementResponsePolicy()
        envelope = _base_envelope()
        tool_trace = [
            {"tool": "search", "status": "success", "payload": [{"ref_no": "1"}, {"ref_no": "2"}]},
        ]
        policy.enrich(envelope, {"payload": None, "query": "laptop", "tool_trace": tool_trace})
        self.assertIn("search_rows=2", envelope["evidence"])

    def test_enrich_repeat_payload_adds_row_count(self):
        policy = ProcurementResponsePolicy()
        envelope = _base_envelope()
        tool_trace = [
            {"tool": "repeat", "status": "success", "payload": [{"supplier": "A"}, {"supplier": "B"}]},
        ]
        policy.enrich(envelope, {"payload": None, "query": "laptop", "tool_trace": tool_trace})
        self.assertIn("repeat_rows=2", envelope["evidence"])

    def test_enrich_split_payload_adds_row_count(self):
        policy = ProcurementResponsePolicy()
        envelope = _base_envelope()
        tool_trace = [
            {"tool": "split", "status": "success", "payload": [{"pattern": "split1"}]},
        ]
        policy.enrich(envelope, {"payload": None, "query": "laptop", "tool_trace": tool_trace})
        self.assertIn("split_rows=1", envelope["evidence"])

    def test_enrich_network_payload_adds_agency_and_competitor_counts(self):
        policy = ProcurementResponsePolicy()
        envelope = _base_envelope()
        tool_trace = [
            {
                "tool": "network",
                "status": "success",
                "payload": {
                    "supplier": "ACME",
                    "agencies_served": ["DICT", "DepEd"],
                    "competitors": [{"supplier": "X"}, {"supplier": "Y"}, {"supplier": "Z"}],
                },
            }
        ]
        policy.enrich(envelope, {"payload": None, "query": "ACME", "tool_trace": tool_trace})
        self.assertIn("network_agencies=2", envelope["evidence"])
        self.assertIn("network_competitors=3", envelope["evidence"])

    def test_enrich_detail_payload_marks_found(self):
        policy = ProcurementResponsePolicy()
        envelope = _base_envelope()
        tool_trace = [
            {"tool": "detail", "status": "success", "payload": {"ref_no": "123", "title": "Test"}},
        ]
        policy.enrich(envelope, {"payload": None, "query": "123", "tool_trace": tool_trace})
        self.assertIn("detail_found=true", envelope["evidence"])

    def test_enrich_detail_empty_payload_no_detail_found(self):
        policy = ProcurementResponsePolicy()
        envelope = _base_envelope()
        tool_trace = [
            {"tool": "detail", "status": "success", "payload": {}},
        ]
        policy.enrich(envelope, {"payload": None, "query": "123", "tool_trace": tool_trace})
        self.assertNotIn("detail_found=true", envelope["evidence"])


class ResponsePolicyProfileTests(unittest.TestCase):
    def test_enrich_supplier_profile_adds_finding_and_evidence(self):
        policy = ProcurementResponsePolicy()
        envelope = _base_envelope()
        payload = {
            "stats": {
                "total_awards": 5,
                "total_value": 2500000,
                "agency_count": 3,
                "agencies": ["DICT", "DepEd", "DOH"],
            },
            "awards": [{"ref_no": "A1"}, {"ref_no": "A2"}],
        }
        policy.enrich(envelope, {"payload": payload, "query": "ACME", "intent": "supplier", "tool_trace": []})
        self.assertIn("total_awards=5", envelope["evidence"])
        self.assertIn("agency_count=3", envelope["evidence"])
        self.assertIn("returned_awards=2", envelope["evidence"])
        self.assertIn("total_value=2500000", envelope["evidence"])
        self.assertTrue(any("ACME" in f["summary"] for f in envelope["findings"]))
        self.assertIn('probid network "ACME"', envelope["next_actions"])

    def test_enrich_agency_profile_adds_finding_and_next_actions(self):
        policy = ProcurementResponsePolicy()
        envelope = _base_envelope()
        payload = {
            "stats": {
                "total_awards": 10,
                "total_value": 5000000,
                "agency_count": 1,
                "agencies": ["DICT"],
            },
            "awards": [{"ref_no": "A1"}],
        }
        policy.enrich(envelope, {"payload": payload, "query": "DICT", "intent": "agency", "tool_trace": []})
        self.assertTrue(any("DICT" in f["summary"] for f in envelope["findings"]))
        self.assertIn('probid awards --agency "DICT"', envelope["next_actions"])
        self.assertIn('probid split "DICT" --gap-days 30', envelope["next_actions"])

    def test_enrich_profile_zero_awards_adds_caveat(self):
        policy = ProcurementResponsePolicy()
        envelope = _base_envelope()
        payload = {
            "stats": {"total_awards": 0, "total_value": 0, "agency_count": 0},
            "awards": [],
        }
        policy.enrich(envelope, {"payload": payload, "query": "UNKNOWN", "intent": "supplier", "tool_trace": []})
        self.assertTrue(any("No award history" in c for c in envelope["caveats"]))

    def test_enrich_profile_preserves_existing_next_actions(self):
        policy = ProcurementResponsePolicy()
        envelope = _base_envelope()
        envelope["next_actions"] = ["existing action"]
        payload = {
            "stats": {"total_awards": 3, "total_value": 100000, "agency_count": 1},
            "awards": [],
        }
        policy.enrich(envelope, {"payload": payload, "query": "ACME", "intent": "supplier", "tool_trace": []})
        self.assertIn("existing action", envelope["next_actions"])


class ResponsePolicyOverpriceTests(unittest.TestCase):
    def test_enrich_overprice_with_results_adds_finding(self):
        policy = ProcurementResponsePolicy()
        envelope = _base_envelope()
        payload = {
            "category": "laptop",
            "threshold": 200,
            "results": [
                {
                    "category": "IT Equipment",
                    "sample_count": 5,
                    "min_price": 50000,
                    "max_price": 200000,
                }
            ],
        }
        policy.enrich(envelope, {"payload": payload, "query": "laptop", "tool_trace": []})
        self.assertIn("overprice_result_count=1", envelope["evidence"])
        self.assertIn("overprice_threshold_pct=200", envelope["evidence"])
        self.assertTrue(any("IT Equipment" in f["summary"] for f in envelope["findings"]))
        self.assertIn('probid probe "laptop" --why', envelope["next_actions"])

    def test_enrich_overprice_no_results_adds_caveat(self):
        policy = ProcurementResponsePolicy()
        envelope = _base_envelope()
        payload = {
            "category": "rare_item",
            "threshold": 200,
            "results": [],
        }
        policy.enrich(envelope, {"payload": payload, "query": "rare_item", "tool_trace": []})
        self.assertTrue(any("No comparable" in c for c in envelope["caveats"]))


class ResponsePolicyNetworkTests(unittest.TestCase):
    def test_enrich_network_with_competitors_adds_finding(self):
        policy = ProcurementResponsePolicy()
        envelope = _base_envelope()
        payload = {
            "supplier": "ACME",
            "agencies_served": ["DICT", "DepEd"],
            "competitors": [
                {"supplier": "BYTEWORKS", "shared_agencies": 3},
                {"supplier": "COMP Corp", "shared_agencies": 2},
            ],
        }
        policy.enrich(envelope, {"payload": payload, "query": "ACME", "tool_trace": []})
        self.assertIn("agencies_served=2", envelope["evidence"])
        self.assertIn("competitor_count=2", envelope["evidence"])
        self.assertTrue(any("BYTEWORKS" in f["summary"] for f in envelope["findings"]))

    def test_enrich_network_no_competitors_adds_caveat(self):
        policy = ProcurementResponsePolicy()
        envelope = _base_envelope()
        payload = {
            "supplier": "SOLO",
            "agencies_served": ["DICT"],
            "competitors": [],
        }
        policy.enrich(envelope, {"payload": payload, "query": "SOLO", "tool_trace": []})
        self.assertTrue(any("No competitor overlap" in c for c in envelope["caveats"]))


class ResponsePolicyIntegrationTests(unittest.TestCase):
    def test_enrich_with_no_payload_no_tool_trace_is_noop(self):
        policy = ProcurementResponsePolicy()
        envelope = _base_envelope()
        policy.enrich(envelope, {"payload": None, "query": "laptop", "tool_trace": []})
        self.assertEqual(envelope["evidence"], [])
        self.assertEqual(envelope["findings"], [])
        self.assertEqual(envelope["caveats"], [])

    def test_enrich_with_non_profile_non_overprice_non_network_payload_is_noop(self):
        policy = ProcurementResponsePolicy()
        envelope = _base_envelope()
        payload = {"some_other_key": "value"}
        policy.enrich(envelope, {"payload": payload, "query": "laptop", "tool_trace": []})
        self.assertEqual(envelope["findings"], [])


if __name__ == "__main__":
    unittest.main()
