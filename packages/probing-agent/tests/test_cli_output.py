"""Unit tests for CLI output rendering helpers."""

import json
import unittest

import click

from probid_probing_agent.cli.output import resolve_output_text


class ResolveOutputTextTests(unittest.TestCase):
    def test_json_output_serializes_result(self):
        result = {"intent": "probe", "query": "laptop", "findings": []}
        text = resolve_output_text(result=result, json_output=True, export_output=False, output_path=None)
        parsed = json.loads(text)
        self.assertEqual(parsed["intent"], "probe")

    def test_non_json_output_returns_string(self):
        result = {"intent": "probe", "query": "laptop"}
        text = resolve_output_text(result=result, json_output=False, export_output=False, output_path=None)
        self.assertIsInstance(text, str)
        self.assertIn("probe", text)

    def test_export_output_json_to_json_file(self):
        result = {
            "export": {
                "format": "json",
                "content": {"query": "laptop", "data": [1, 2, 3]},
            }
        }
        text = resolve_output_text(result=result, json_output=False, export_output=True, output_path="export.json")
        parsed = json.loads(text)
        self.assertEqual(parsed["query"], "laptop")

    def test_export_output_rejects_text_to_json_file(self):
        result = {
            "export": {
                "format": "markdown",
                "content": "# Report",
            }
        }
        with self.assertRaises(click.UsageError) as ctx:
            resolve_output_text(result=result, json_output=False, export_output=True, output_path="report.json")
        self.assertIn("Text export", str(ctx.exception))

    def test_export_output_markdown_to_md_file(self):
        result = {
            "export": {
                "format": "markdown",
                "content": "# Procurement Report\n\nFindings here.",
            }
        }
        text = resolve_output_text(result=result, json_output=False, export_output=True, output_path="report.md")
        self.assertEqual(text, "# Procurement Report\n\nFindings here.")

    def test_export_output_rejects_structured_to_md_file(self):
        result = {
            "export": {
                "format": "json",
                "content": {"key": "val"},
            }
        }
        with self.assertRaises(click.UsageError) as ctx:
            resolve_output_text(result=result, json_output=False, export_output=True, output_path="export.md")
        self.assertIn("Structured export", str(ctx.exception))

    def test_export_output_csv_to_csv_file(self):
        result = {
            "export": {
                "format": "csv",
                "content": 'section,detail\nquery,"laptop"',
            }
        }
        text = resolve_output_text(result=result, json_output=False, export_output=True, output_path="summary.csv")
        self.assertEqual(text, 'section,detail\nquery,"laptop"')

    def test_export_output_rejects_non_csv_to_csv_file(self):
        result = {
            "export": {
                "format": "json",
                "content": {"key": "val"},
            }
        }
        with self.assertRaises(click.UsageError) as ctx:
            resolve_output_text(result=result, json_output=False, export_output=True, output_path="export.csv")
        self.assertIn("Only CSV", str(ctx.exception))

    def test_export_output_no_export_raises(self):
        result = {"intent": "probe"}
        with self.assertRaises(click.UsageError) as ctx:
            resolve_output_text(result=result, json_output=False, export_output=True, output_path=None)
        self.assertIn("did not produce export content", str(ctx.exception))

    def test_export_output_to_stdout_json(self):
        result = {
            "export": {
                "format": "json",
                "content": {"key": "val"},
            }
        }
        text = resolve_output_text(result=result, json_output=False, export_output=True, output_path=None)
        parsed = json.loads(text)
        self.assertEqual(parsed["key"], "val")

    def test_export_output_to_stdout_text(self):
        result = {
            "export": {
                "format": "markdown",
                "content": "# Report",
            }
        }
        text = resolve_output_text(result=result, json_output=False, export_output=True, output_path=None)
        self.assertEqual(text, "# Report")

    def test_markdown_extension_accepted(self):
        result = {
            "export": {
                "format": "markdown",
                "content": "# Report",
            }
        }
        text = resolve_output_text(result=result, json_output=False, export_output=True, output_path="report.markdown")
        self.assertEqual(text, "# Report")

    def test_timeline_to_md_file(self):
        result = {
            "export": {
                "format": "timeline",
                "content": "# Timeline\n1. Step one",
            }
        }
        text = resolve_output_text(result=result, json_output=False, export_output=True, output_path="timeline.md")
        self.assertIn("Timeline", text)

    def test_findings_table_to_md_file(self):
        result = {
            "export": {
                "format": "findings_table",
                "content": "| Finding | Details |\n| --- | --- |",
            }
        }
        text = resolve_output_text(result=result, json_output=False, export_output=True, output_path="findings.md")
        self.assertIn("| Finding", text)


if __name__ == "__main__":
    unittest.main()
