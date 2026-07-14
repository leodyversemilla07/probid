"""Unit tests for followup_handlers — extracted explanatory follow-up logic."""

import unittest

from probid_probing_agent.core.followup_handlers import (
    REEXPORT_FORMAT_ALIASES,
    build_audit_followup_response,
    build_explain_response,
    build_export_followup_response,
    dispatch_followup,
    handle_artifact_followup,
    handle_explanation_followup,
    handle_export_audit_followup,
    handle_style_followup,
    prompt_is,
    resolve_export_artifact_for_prompt,
    split_context_items,
    summary_findings,
)


def _base_memory(**overrides):
    """Build a minimal memory dict for handler tests."""
    memory = {
        "query": "laptop",
        "top_summary": "ACME won 3 awards across 2 agencies.",
        "second_summary": "BYTEWORKS won 2 awards across 1 agency.",
        "top_evidence": "supplier=ACME || award_count=3",
        "last_caveats": "High frequency can be legitimate || Verify market depth",
        "last_evidence": "steps_executed=2 || awards_rows=5",
        "last_next_actions": 'probid probe "laptop" --why || probid search "laptop"',
        "top_evidence_items": ["supplier=ACME", "award_count=3"],
        "evidence_items": ["steps_executed=2", "awards_rows=5"],
        "caveat_items": ["High frequency can be legitimate", "Verify market depth"],
        "next_items": ['probid probe "laptop" --why', 'probid search "laptop"'],
        "top_ref_id": "12905086",
        "last_export_format": "json",
        "last_export_path": "/tmp/export.json",
        "last_export_destination": "file",
        "recent_exports": ["json:/tmp/export.json", "markdown:/tmp/report.md"],
        "last_export_artifact": None,
    }
    memory.update(overrides)
    return memory


def _empty_memory():
    return {
        "query": "",
        "top_summary": "",
        "second_summary": "",
        "top_evidence": "",
        "last_caveats": "",
        "last_evidence": "",
        "last_next_actions": "",
        "top_evidence_items": [],
        "evidence_items": [],
        "caveat_items": [],
        "next_items": [],
        "top_ref_id": "",
        "last_export_format": "",
        "last_export_path": "",
        "last_export_destination": "",
        "recent_exports": [],
        "last_export_artifact": None,
    }


# ── Helper tests ──


class SplitContextItemsTests(unittest.TestCase):
    def test_splits_delimited_string(self):
        result = split_context_items("a || b || c")
        self.assertEqual(result, ["a", "b", "c"])

    def test_empty_string_returns_empty(self):
        self.assertEqual(split_context_items(""), [])

    def test_none_returns_empty(self):
        self.assertEqual(split_context_items(None), [])

    def test_respects_limit(self):
        result = split_context_items("a || b || c", limit=2)
        self.assertEqual(result, ["a", "b"])

    def test_filters_empty_segments(self):
        result = split_context_items("a ||  || b")
        self.assertEqual(result, ["a", "b"])


class SummaryFindingsTests(unittest.TestCase):
    def test_builds_findings_from_lines(self):
        result = summary_findings("Finding A", "Finding B")
        self.assertEqual(result, [{"summary": "Finding A"}, {"summary": "Finding B"}])

    def test_skips_empty_lines(self):
        result = summary_findings("A", "", "B")
        self.assertEqual(result, [{"summary": "A"}, {"summary": "B"}])

    def test_empty_input(self):
        self.assertEqual(summary_findings(), [])


class PromptIsTests(unittest.TestCase):
    def test_matches_variant(self):
        self.assertTrue(prompt_is("hello", "hello", "world"))

    def test_no_match(self):
        self.assertFalse(prompt_is("hello", "world", "foo"))

    def test_empty_variants(self):
        self.assertFalse(prompt_is("hello"))

    def test_matches_variant_with_trailing_punctuation(self):
        self.assertTrue(prompt_is("what are the caveats??", "what are the caveats?"))

    def test_matches_variant_with_extra_spacing(self):
        self.assertTrue(prompt_is("  make   this  a markdown report  ", "make this a markdown report"))

    def test_matches_variant_with_trailing_words(self):
        self.assertTrue(prompt_is("list prior exports please", "list prior exports"))


class BuildExplainResponseTests(unittest.TestCase):
    def test_minimal_response(self):
        result = build_explain_response(query="q", assumption="a")
        self.assertEqual(result["intent"], "explain")
        self.assertEqual(result["query"], "q")
        self.assertEqual(result["assumptions"], ["a"])
        self.assertEqual(result["evidence"], [])
        self.assertEqual(result["findings"], [])
        self.assertEqual(result["caveats"], [])
        self.assertEqual(result["next_actions"], [])
        self.assertEqual(result["tool_trace"], [])

    def test_assumption_list_preserved(self):
        result = build_explain_response(query="q", assumption=["a1", "a2"])
        self.assertEqual(result["assumptions"], ["a1", "a2"])

    def test_export_included_when_provided(self):
        result = build_explain_response(query="q", assumption="a", export={"format": "json", "content": {}})
        self.assertEqual(result["export"]["format"], "json")

    def test_export_excluded_when_none(self):
        result = build_explain_response(query="q", assumption="a")
        self.assertNotIn("export", result)


class BuildExportFollowupResponseTests(unittest.TestCase):
    def test_includes_export_field(self):
        result = build_export_followup_response(
            query="q",
            assumption="a",
            evidence=[],
            findings_lines=["line1"],
            caveats=[],
            next_actions=[],
            export_format="json",
            export_content={"key": "val"},
        )
        self.assertEqual(result["export"]["format"], "json")
        self.assertEqual(result["export"]["content"], {"key": "val"})
        self.assertEqual(result["findings"], [{"summary": "line1"}])


class BuildAuditFollowupResponseTests(unittest.TestCase):
    def test_no_next_actions(self):
        result = build_audit_followup_response(query="q", assumption="a", findings_lines=["finding"])
        self.assertEqual(result["next_actions"], [])
        self.assertEqual(result["findings"], [{"summary": "finding"}])


# ── Explanation handler tests ──


class ExplanationHandlerTests(unittest.TestCase):
    def test_explain_top_finding(self):
        memory = _base_memory()
        result = handle_explanation_followup("explain the top finding", memory)
        self.assertIsNotNone(result)
        self.assertEqual(result["intent"], "explain")
        self.assertIn("ACME", result["findings"][0]["summary"])

    def test_explain_top_finding_variant(self):
        memory = _base_memory()
        result = handle_explanation_followup("what does the top finding mean?", memory)
        self.assertIsNotNone(result)

    def test_evidence_support(self):
        memory = _base_memory()
        result = handle_explanation_followup("what evidence supports that?", memory)
        self.assertIsNotNone(result)
        self.assertIn("supplier=ACME", result["evidence"])

    def test_caveats_replay(self):
        memory = _base_memory()
        result = handle_explanation_followup("what are the caveats?", memory)
        self.assertIsNotNone(result)
        self.assertEqual(len(result["caveats"]), 2)

    def test_simple_summary(self):
        memory = _base_memory()
        result = handle_explanation_followup("summarize the last result simply", memory)
        self.assertIsNotNone(result)
        self.assertIn("ACME", result["findings"][0]["summary"])

    def test_compare_top_two(self):
        memory = _base_memory()
        result = handle_explanation_followup("compare the top two findings", memory)
        self.assertIsNotNone(result)
        self.assertEqual(len(result["findings"]), 2)
        self.assertIn("ACME", result["findings"][0]["summary"])
        self.assertIn("BYTEWORKS", result["findings"][1]["summary"])

    def test_top_finding_caveats(self):
        memory = _base_memory()
        result = handle_explanation_followup("show only the caveats for the top finding", memory)
        self.assertIsNotNone(result)
        self.assertEqual(len(result["caveats"]), 2)

    def test_strongest_finding(self):
        memory = _base_memory()
        result = handle_explanation_followup("which finding is strongest?", memory)
        self.assertIsNotNone(result)
        self.assertIn("Strongest", result["findings"][0]["summary"])

    def test_next_checks(self):
        memory = _base_memory()
        result = handle_explanation_followup("what should i check next?", memory)
        self.assertIsNotNone(result)
        self.assertEqual(len(result["next_actions"]), 2)

    def test_no_match_returns_none(self):
        memory = _base_memory()
        result = handle_explanation_followup("completely unrelated prompt", memory)
        self.assertIsNone(result)

    def test_empty_memory_returns_none(self):
        result = handle_explanation_followup("explain the top finding", _empty_memory())
        self.assertIsNone(result)


# ── Style handler tests ──


class StyleHandlerTests(unittest.TestCase):
    def test_more_concise(self):
        memory = _base_memory()
        result = handle_style_followup("make that more concise", memory)
        self.assertIsNotNone(result)
        # Should take first sentence of top_summary
        self.assertIn("ACME", result["findings"][0]["summary"])

    def test_non_technical_reader(self):
        memory = _base_memory()
        result = handle_style_followup("write that for a non-technical reader", memory)
        self.assertIsNotNone(result)
        self.assertIn("In simple terms", result["findings"][0]["summary"])

    def test_checklist_version(self):
        memory = _base_memory()
        result = handle_style_followup("turn that into a checklist", memory)
        self.assertIsNotNone(result)
        self.assertIn("Review finding", result["findings"][0]["summary"])

    def test_safest_next_command(self):
        memory = _base_memory()
        result = handle_style_followup("what is the safest next command to run?", memory)
        self.assertIsNotNone(result)
        self.assertEqual(len(result["next_actions"]), 1)

    def test_no_match_returns_none(self):
        memory = _base_memory()
        result = handle_style_followup("unrelated", memory)
        self.assertIsNone(result)

    def test_empty_memory_returns_none(self):
        result = handle_style_followup("make that more concise", _empty_memory())
        self.assertIsNone(result)


# ── Artifact handler tests ──


class ArtifactHandlerTests(unittest.TestCase):
    def test_investigation_note(self):
        memory = _base_memory()
        result = handle_artifact_followup("turn this into an investigation note", memory)
        self.assertIsNotNone(result)
        self.assertTrue(any("Subject:" in f["summary"] for f in result["findings"]))

    def test_short_memo(self):
        memory = _base_memory()
        result = handle_artifact_followup("draft a short memo", memory)
        self.assertIsNotNone(result)
        self.assertTrue(any("Memo:" in f["summary"] for f in result["findings"]))

    def test_structured_recap(self):
        memory = _base_memory()
        result = handle_artifact_followup("format this as findings, evidence, caveats, next steps", memory)
        self.assertIsNotNone(result)
        self.assertTrue(any("Findings:" in f["summary"] for f in result["findings"]))

    def test_json_export(self):
        memory = _base_memory()
        result = handle_artifact_followup("turn this into json", memory)
        self.assertIsNotNone(result)
        self.assertEqual(result["export"]["format"], "json")
        self.assertIn("query", result["export"]["content"])

    def test_markdown_report(self):
        memory = _base_memory()
        result = handle_artifact_followup("make this a markdown report", memory)
        self.assertIsNotNone(result)
        self.assertEqual(result["export"]["format"], "markdown")
        self.assertIn("# Procurement Probe Report", result["export"]["content"])

    def test_case_summary(self):
        memory = _base_memory()
        result = handle_artifact_followup("export a compact case summary", memory)
        self.assertIsNotNone(result)
        self.assertEqual(result["export"]["format"], "case_summary")

    def test_csv_summary(self):
        memory = _base_memory()
        result = handle_artifact_followup("export a csv summary", memory)
        self.assertIsNotNone(result)
        self.assertEqual(result["export"]["format"], "csv")
        self.assertIn("section,detail", result["export"]["content"])

    def test_case_timeline(self):
        memory = _base_memory()
        result = handle_artifact_followup("make this a case timeline", memory)
        self.assertIsNotNone(result)
        self.assertEqual(result["export"]["format"], "timeline")
        self.assertIn("# Case Timeline", result["export"]["content"])

    def test_findings_table(self):
        memory = _base_memory()
        result = handle_artifact_followup("turn this into a findings table", memory)
        self.assertIsNotNone(result)
        self.assertEqual(result["export"]["format"], "findings_table")
        self.assertIn("| Section | Details |", result["export"]["content"])

    def test_handoff_note(self):
        memory = _base_memory()
        result = handle_artifact_followup("generate a handoff note for another analyst", memory)
        self.assertIsNotNone(result)
        self.assertEqual(result["export"]["format"], "handoff")
        self.assertIn("scope", result["export"]["content"])

    def test_no_match_returns_none(self):
        memory = _base_memory()
        result = handle_artifact_followup("unrelated", memory)
        self.assertIsNone(result)

    def test_empty_memory_returns_none(self):
        result = handle_artifact_followup("turn this into json", _empty_memory())
        self.assertIsNone(result)


# ── Export audit handler tests ──


class ExportAuditHandlerTests(unittest.TestCase):
    def test_show_last_export_destination(self):
        memory = _base_memory()
        result = handle_export_audit_followup("show last export destination", memory)
        self.assertIsNotNone(result)
        self.assertIn("/tmp/export.json", result["findings"][0]["summary"])

    def test_last_export_format(self):
        memory = _base_memory()
        result = handle_export_audit_followup("what was the last export format?", memory)
        self.assertIsNotNone(result)
        self.assertIn("json", result["findings"][0]["summary"])

    def test_list_prior_exports(self):
        memory = _base_memory()
        result = handle_export_audit_followup("list prior exports", memory)
        self.assertIsNotNone(result)
        self.assertEqual(len(result["findings"]), 2)

    def test_reexport_last_artifact(self):
        artifact = {"export_format": "json", "export_content": {"key": "val"}, "output_path": "/tmp/e.json"}
        memory = _base_memory(last_export_artifact=artifact)
        result = handle_export_audit_followup("re-export the last artifact", memory)
        self.assertIsNotNone(result)
        self.assertEqual(result["export"]["format"], "json")

    def test_reexport_format_alias(self):
        artifact = {"export_format": "markdown", "export_content": "# Report", "output_path": None}
        memory = _base_memory(last_export_artifact=artifact)
        result = handle_export_audit_followup("re-export the last markdown report", memory)
        self.assertIsNotNone(result)
        self.assertEqual(result["export"]["format"], "markdown")

    def test_mismatched_reexport_alias_returns_none(self):
        artifact = {"export_format": "json", "export_content": {}, "output_path": None}
        memory = _base_memory(last_export_artifact=artifact)
        result = handle_export_audit_followup("re-export the last markdown report", memory)
        self.assertIsNone(result)

    def test_no_export_data_returns_none(self):
        memory = _base_memory(
            last_export_format="",
            last_export_path="",
            last_export_destination="",
            recent_exports=[],
        )
        result = handle_export_audit_followup("show last export destination", memory)
        self.assertIsNone(result)


# ── Dispatch chain tests ──


class DispatchFollowupTests(unittest.TestCase):
    def test_dispatch_returns_first_match(self):
        memory = _base_memory()
        result = dispatch_followup("explain the top finding", memory)
        self.assertIsNotNone(result)
        self.assertIn("ACME", result["findings"][0]["summary"])

    def test_dispatch_returns_none_for_no_match(self):
        memory = _base_memory()
        result = dispatch_followup("completely random input", memory)
        self.assertIsNone(result)

    def test_dispatch_custom_handler_chain(self):
        def always_match(prompt, memory):
            return {"intent": "custom", "query": prompt}

        result = dispatch_followup("test", _base_memory(), handlers=[always_match])
        self.assertIsNotNone(result)
        self.assertEqual(result["intent"], "custom")

    def test_dispatch_skips_none_handlers(self):
        def never_match(prompt, memory):
            return None

        def always_match(prompt, memory):
            return {"intent": "matched"}

        result = dispatch_followup("test", _base_memory(), handlers=[never_match, never_match, always_match])
        self.assertIsNotNone(result)
        self.assertEqual(result["intent"], "matched")


# ── Reexport format aliases tests ──


class ReexportFormatAliasesTests(unittest.TestCase):
    def test_all_formats_have_aliases(self):
        expected = {"json", "markdown", "csv", "timeline", "findings_table", "handoff", "case_summary"}
        self.assertEqual(set(REEXPORT_FORMAT_ALIASES.keys()), expected)

    def test_json_aliases(self):
        self.assertIn("re-export the last json export", REEXPORT_FORMAT_ALIASES["json"])
        self.assertIn("re-export the last json artifact", REEXPORT_FORMAT_ALIASES["json"])

    def test_markdown_aliases(self):
        self.assertIn("re-export the last markdown report", REEXPORT_FORMAT_ALIASES["markdown"])

    def test_resolve_export_artifact_with_matching_prompt(self):
        artifact = {"export_format": "json", "export_content": {}}
        result = resolve_export_artifact_for_prompt("re-export the last json export", artifact)
        self.assertEqual(result, artifact)

    def test_resolve_export_artifact_with_none_artifact(self):
        result = resolve_export_artifact_for_prompt("re-export the last artifact", None)
        self.assertIsNone(result)

    def test_resolve_export_artifact_with_non_dict(self):
        result = resolve_export_artifact_for_prompt("re-export the last artifact", "not a dict")
        self.assertIsNone(result)


if __name__ == "__main__":
    unittest.main()
