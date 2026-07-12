"""Unit tests for the probid intent planner."""

import unittest

from probid_probing_agent.core.planner import (
    _extract_agency,
    _extract_query,
    _extract_supplier_name,
    _strip_session_context,
    _to_cli_equivalent,
    normalize_plan,
    plan_for_input,
    supported_tools,
)

# ── Helper extraction tests ──


class StripSessionContextTests(unittest.TestCase):
    def test_strips_context_block(self):
        text = "[Session context]\n- agency: DICT\n- query: laptop\n\nprobe laptop"
        cleaned, ctx = _strip_session_context(text)
        self.assertEqual(ctx["agency"], "DICT")
        self.assertEqual(ctx["query"], "laptop")
        self.assertNotIn("Session context", cleaned)

    def test_no_context_returns_original(self):
        text = "probe laptop"
        cleaned, ctx = _strip_session_context(text)
        self.assertEqual(cleaned, text)
        self.assertEqual(ctx, {})

    def test_empty_text(self):
        cleaned, ctx = _strip_session_context("")
        self.assertEqual(cleaned, "")
        self.assertEqual(ctx, {})


class ExtractQueryTests(unittest.TestCase):
    def test_strips_probe_prefix(self):
        self.assertEqual(_extract_query("probe laptop"), "laptop")

    def test_strips_search_prefix(self):
        self.assertEqual(_extract_query("search server"), "server")

    def test_strips_analyze_prefix(self):
        self.assertEqual(_extract_query("analyze procurement patterns"), "procurement patterns")

    def test_strips_tell_me(self):
        result = _extract_query("tell me about laptop procurement")
        self.assertNotIn("tell me", result)

    def test_strips_possible(self):
        result = _extract_query("check if possible laptop risks")
        self.assertNotIn("possible", result)

    def test_preserves_original_when_no_prefix(self):
        result = _extract_query("laptop")
        self.assertEqual(result, "laptop")

    def test_cleans_whitespace(self):
        result = _extract_query("  probe   laptop  ")
        self.assertEqual(result, "laptop")


class ExtractAgencyTests(unittest.TestCase):
    def test_extracts_uppercase_agency(self):
        result = _extract_agency("probe laptop in DICT")
        self.assertEqual(result, "DICT")

    def test_extracts_title_case_agency_with_for_prefix(self):
        result = _extract_agency("probe laptop for Education")
        self.assertEqual(result, "Education")

    def test_returns_empty_when_no_agency(self):
        result = _extract_agency("probe laptop")
        self.assertEqual(result, "")

    def test_ignores_short_matches(self):
        result = _extract_agency("probe laptop in X")
        self.assertEqual(result, "")

    def test_extracts_quoted_uppercase_supplier_as_agency(self):
        # Quoted all-uppercase strings are treated as agency names
        result = _extract_agency('check "DICT" awards')
        self.assertEqual(result, "DICT")


class ExtractSupplierNameTests(unittest.TestCase):
    def test_extracts_quoted_supplier(self):
        result = _extract_supplier_name('check supplier "ACME Corporation"')
        self.assertEqual(result, "ACME Corporation")

    def test_extracts_unquoted_supplier(self):
        result = _extract_supplier_name("check supplier ACME Corp")
        self.assertEqual(result, "ACME Corp")

    def test_returns_empty_when_no_supplier(self):
        result = _extract_supplier_name("probe laptop")
        self.assertEqual(result, "")


# ── CLI equivalent tests ──


class CliEquivalentTests(unittest.TestCase):
    def test_probe_basic(self):
        result = _to_cli_equivalent("probe", {"query": "laptop"})
        self.assertIn("probid probe", result)
        self.assertIn("laptop", result)

    def test_probe_with_agency(self):
        result = _to_cli_equivalent("probe", {"query": "laptop", "agency": "DICT"})
        self.assertIn('--agency "DICT"', result)

    def test_search(self):
        result = _to_cli_equivalent("search", {"query": "laptop"})
        self.assertIn("probid search", result)
        self.assertIn("laptop", result)

    def test_detail(self):
        result = _to_cli_equivalent("detail", {"ref_id": "12905086"})
        self.assertEqual(result, "probid detail 12905086")

    def test_awards_basic(self):
        result = _to_cli_equivalent("awards", {})
        self.assertEqual(result, "probid awards")

    def test_awards_with_filters(self):
        result = _to_cli_equivalent("awards", {"agency": "DICT", "supplier": "ACME"})
        self.assertIn("--agency", result)
        self.assertIn("--supplier", result)

    def test_supplier(self):
        result = _to_cli_equivalent("supplier", {"name": "ACME"})
        self.assertEqual(result, 'probid supplier "ACME"')

    def test_agency(self):
        result = _to_cli_equivalent("agency", {"name": "DICT"})
        self.assertEqual(result, 'probid agency "DICT"')

    def test_repeat(self):
        result = _to_cli_equivalent("repeat", {"min_count": 5})
        self.assertIn("probid repeat", result)
        self.assertIn("--min-count 5", result)

    def test_split_uses_positional_arg(self):
        result = _to_cli_equivalent("split", {"agency": "DICT", "gap_days": 15})
        self.assertIn("probid split", result)
        self.assertIn('"DICT"', result)
        self.assertIn("--gap-days 15", result)

    def test_network(self):
        result = _to_cli_equivalent("network", {"supplier_name": "ACME"})
        self.assertEqual(result, 'probid network "ACME"')

    def test_overprice(self):
        result = _to_cli_equivalent("overprice", {"category": "laptop", "threshold": 150})
        self.assertIn("probid overprice", result)
        self.assertIn("--threshold 150", result)


# ── Plan normalization tests ──


class NormalizePlanTests(unittest.TestCase):
    def test_normalize_preserves_valid_plan(self):
        plan = {
            "intent": "probe",
            "query": "laptop",
            "steps": [{"tool": "probe", "args": {"query": "laptop"}, "cli_equivalent": 'probid probe "laptop"'}],
        }
        result = normalize_plan(plan)
        self.assertEqual(result["intent"], "probe")
        self.assertEqual(len(result["steps"]), 1)

    def test_normalize_rejects_unsupported_tool(self):
        plan = {
            "intent": "probe",
            "query": "laptop",
            "steps": [{"tool": "nonexistent_tool", "args": {}}],
        }
        with self.assertRaises(ValueError) as ctx:
            normalize_plan(plan)
        self.assertIn("nonexistent_tool", str(ctx.exception))

    def test_normalize_adds_missing_cli_equivalent(self):
        plan = {
            "intent": "probe",
            "query": "laptop",
            "steps": [{"tool": "probe", "args": {"query": "laptop"}}],
        }
        result = normalize_plan(plan)
        self.assertIn("probid probe", result["steps"][0]["cli_equivalent"])


class SupportedToolsTests(unittest.TestCase):
    def test_returns_expected_tools(self):
        tools = supported_tools()
        expected = {
            "probe",
            "search",
            "detail",
            "awards",
            "supplier",
            "agency",
            "repeat",
            "split",
            "network",
            "overprice",
        }
        self.assertEqual(tools, expected)


# ── Full plan_for_input tests ──


class PlanForInputProbeTests(unittest.TestCase):
    def test_basic_probe(self):
        plan = plan_for_input("probe laptop")
        self.assertEqual(plan["intent"], "probe")
        self.assertEqual(plan["query"], "laptop")
        self.assertEqual(plan["steps"][0]["tool"], "probe")

    def test_probe_with_agency(self):
        plan = plan_for_input("probe laptop in DICT")
        self.assertEqual(plan["intent"], "probe")
        self.assertIn("laptop", plan["query"])

    def test_probe_why_uses_context_query(self):
        plan = plan_for_input("why")
        self.assertEqual(plan["intent"], "probe")

    def test_probe_high_confidence(self):
        plan = plan_for_input("show only high confidence results for laptop")
        self.assertEqual(plan["intent"], "probe")
        self.assertEqual(plan["steps"][0]["args"]["min_confidence"], "high")


class PlanForInputDetailTests(unittest.TestCase):
    def test_detail_by_ref_number(self):
        plan = plan_for_input("detail 12905086")
        self.assertEqual(plan["intent"], "detail")
        self.assertEqual(plan["steps"][0]["args"]["ref_id"], "12905086")

    def test_detail_first_ref_requires_context(self):
        # "detail the first ref" only works when top_ref_id is in session context
        # Without context, it falls through to probe
        plan = plan_for_input("detail the first ref")
        self.assertEqual(plan["intent"], "probe")


class PlanForInputAwardsTests(unittest.TestCase):
    def test_awards_basic(self):
        plan = plan_for_input("awards")
        self.assertEqual(plan["intent"], "awards")
        self.assertEqual(plan["steps"][0]["tool"], "awards")

    def test_awards_with_probe(self):
        plan = plan_for_input("probe risks for laptop awards in DICT")
        self.assertEqual(plan["intent"], "probe")
        tools = [s["tool"] for s in plan["steps"]]
        self.assertIn("awards", tools)
        self.assertIn("probe", tools)


class PlanForInputAnalysisTests(unittest.TestCase):
    def test_repeat_intent(self):
        plan = plan_for_input("repeat awardees")
        self.assertEqual(plan["intent"], "repeat")
        self.assertEqual(plan["steps"][0]["tool"], "repeat")

    def test_split_intent(self):
        plan = plan_for_input("split DICT")
        self.assertEqual(plan["intent"], "split")
        self.assertEqual(plan["steps"][0]["args"]["agency"], "DICT")

    def test_overprice_intent(self):
        plan = plan_for_input("overprice laptop")
        self.assertEqual(plan["intent"], "overprice")
        self.assertEqual(plan["steps"][0]["tool"], "overprice")

    def test_network_requires_quoted_supplier(self):
        # "supplier network for ACME Corporation" — supplier not extracted (not quoted)
        # Falls through to probe
        plan = plan_for_input("supplier network for ACME Corporation")
        self.assertEqual(plan["intent"], "probe")

    def test_network_with_quoted_supplier(self):
        plan = plan_for_input('supplier network for "ACME Corporation"')
        self.assertEqual(plan["intent"], "supplier")
        tools = [s["tool"] for s in plan["steps"]]
        self.assertIn("network", tools)

    def test_supplier_requires_quoted_name(self):
        plan = plan_for_input('supplier "ACME Corporation"')
        self.assertEqual(plan["intent"], "supplier")
        self.assertEqual(plan["steps"][0]["tool"], "supplier")

    def test_agency_requires_in_prefix(self):
        # "agency DICT" — agency not extracted (no in/for/at/from prefix)
        plan = plan_for_input("agency DICT")
        self.assertEqual(plan["intent"], "probe")

    def test_agency_with_in_prefix(self):
        plan = plan_for_input("probe in DICT")
        self.assertEqual(plan["steps"][0]["args"]["agency"], "DICT")


class PlanForInputFallbackTests(unittest.TestCase):
    def test_unknown_input_defaults_to_probe(self):
        plan = plan_for_input("tell me about something random")
        self.assertEqual(plan["intent"], "probe")

    def test_search_defaults_to_probe(self):
        # "search laptop" — no search-specific handler, falls through to probe
        plan = plan_for_input("search laptop")
        self.assertEqual(plan["intent"], "probe")


# ── CLI equivalent round-trip tests ──


class PlanCliEquivalentRoundTripTests(unittest.TestCase):
    def test_probe_plan_has_valid_cli_equivalent(self):
        plan = plan_for_input("probe laptop")
        cli = plan["steps"][0]["cli_equivalent"]
        self.assertIn("probid probe", cli)
        self.assertIn("laptop", cli)

    def test_probe_with_agency_has_multi_step_cli(self):
        plan = plan_for_input("probe laptop in DICT")
        # With agency, plan starts with awards step
        cli = plan["steps"][0]["cli_equivalent"]
        self.assertIn("probid awards", cli)

    def test_awards_plan_has_valid_cli_equivalent(self):
        plan = plan_for_input("awards")
        cli = plan["steps"][0]["cli_equivalent"]
        self.assertIn("probid awards", cli)

    def test_repeat_plan_has_valid_cli_equivalent(self):
        plan = plan_for_input("repeat awardees")
        cli = plan["steps"][0]["cli_equivalent"]
        self.assertIn("probid repeat", cli)

    def test_split_plan_has_valid_cli_equivalent(self):
        plan = plan_for_input("split DICT")
        cli = plan["steps"][0]["cli_equivalent"]
        self.assertIn("probid split", cli)


if __name__ == "__main__":
    unittest.main()
