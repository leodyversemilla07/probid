"""Unit tests for AI provider JSON parsing utilities."""

import json
import unittest

from probid_probing_agent.core.providers_ai import (
    _try_parse_dict,
    _validate_plan_shape,
    parse_llm_plan,
)


# Valid plan template
def _valid_plan(**overrides) -> dict:
    plan = {
        "intent": "probe",
        "query": "laptop",
        "steps": [
            {
                "tool": "probe",
                "args": {"query": "laptop"},
                "cli_equivalent": 'probid probe "laptop"',
            }
        ],
    }
    plan.update(overrides)
    return plan


class ParseLlmPlanTests(unittest.TestCase):
    """Tests for the main parse_llm_plan entry point."""

    def test_parse_raw_json(self):
        text = json.dumps(_valid_plan())
        result = parse_llm_plan(text)
        self.assertEqual(result["intent"], "probe")
        self.assertEqual(result["query"], "laptop")

    def test_parse_fenced_json(self):
        plan = _valid_plan()
        text = f"Here is the plan:\n```json\n{json.dumps(plan)}\n```"
        result = parse_llm_plan(text)
        self.assertEqual(result["intent"], "probe")

    def test_parse_fenced_without_json_label(self):
        plan = _valid_plan()
        text = f"```\n{json.dumps(plan)}\n```"
        result = parse_llm_plan(text)
        self.assertEqual(result["intent"], "probe")

    def test_parse_with_surrounding_text(self):
        plan = _valid_plan(intent="search")
        text = f"I'll search for that. {json.dumps(plan)} Hope that helps!"
        result = parse_llm_plan(text)
        self.assertEqual(result["intent"], "search")

    def test_parse_with_prefix_text_before_json(self):
        plan = _valid_plan()
        text = f"Sure, let me help.\n{json.dumps(plan)}"
        result = parse_llm_plan(text)
        self.assertEqual(result["intent"], "probe")

    def test_raises_on_empty_input(self):
        with self.assertRaises(json.JSONDecodeError):
            parse_llm_plan("")

    def test_raises_on_whitespace_only(self):
        with self.assertRaises(json.JSONDecodeError):
            parse_llm_plan("   \n  \t  ")

    def test_raises_on_no_json(self):
        with self.assertRaises(json.JSONDecodeError):
            parse_llm_plan("I don't understand what you're asking.")

    def test_raises_on_invalid_json(self):
        with self.assertRaises(json.JSONDecodeError):
            parse_llm_plan("{not valid json}")

    def test_raises_on_non_dict_json(self):
        with self.assertRaises(ValueError, msg="plan must be a dictionary"):
            parse_llm_plan('["not", "a", "dict"]')

    def test_raises_on_non_dict_after_fenced(self):
        text = '```\n["array"]\n```'
        with self.assertRaises(ValueError):
            parse_llm_plan(text)

    def test_multiple_fenced_blocks_uses_first_valid(self):
        plan = _valid_plan()
        text = f"First:\n```json\n{json.dumps(plan)}\n```\n\nAlso:\n```json\n42\n```"
        result = parse_llm_plan(text)
        self.assertEqual(result["intent"], "probe")

    def test_nested_json_in_text(self):
        plan = _valid_plan()
        prefix = "Some analysis text... "
        suffix = " ...end of response."
        text = f"{prefix}{json.dumps(plan)}{suffix}"
        result = parse_llm_plan(text)
        self.assertEqual(result["intent"], "probe")

    def test_none_input_raises(self):
        with self.assertRaises((json.JSONDecodeError, TypeError)):
            parse_llm_plan(None)


class ValidatePlanShapeTests(unittest.TestCase):
    """Tests for plan shape validation."""

    def test_valid_plan_passes(self):
        plan = _valid_plan()
        result = _validate_plan_shape(plan)
        self.assertEqual(result["intent"], "probe")

    def test_missing_intent_raises(self):
        plan = _valid_plan()
        del plan["intent"]
        with self.assertRaises(ValueError, msg="missing required keys"):
            _validate_plan_shape(plan)

    def test_missing_query_raises(self):
        plan = _valid_plan()
        del plan["query"]
        with self.assertRaises(ValueError, msg="missing required keys"):
            _validate_plan_shape(plan)

    def test_missing_steps_raises(self):
        plan = _valid_plan()
        del plan["steps"]
        with self.assertRaises(ValueError, msg="missing required keys"):
            _validate_plan_shape(plan)

    def test_steps_not_list_raises(self):
        plan = _valid_plan(steps="not a list")
        with self.assertRaises(ValueError, msg="steps must be a list"):
            _validate_plan_shape(plan)

    def test_non_dict_raises(self):
        with self.assertRaises(ValueError, msg="plan must be a dictionary"):
            _validate_plan_shape("not a dict")

    def test_empty_steps_list_passes(self):
        plan = _valid_plan(steps=[])
        result = _validate_plan_shape(plan)
        self.assertEqual(result["steps"], [])


class TryParseDictTests(unittest.TestCase):
    """Tests for the _try_parse_dict helper."""

    def test_valid_json_dict(self):
        result = _try_parse_dict('{"a": 1}')
        self.assertEqual(result, {"a": 1})

    def test_json_array_returns_none(self):
        result = _try_parse_dict("[1, 2, 3]")
        self.assertIsNone(result)

    def test_raw_decode_from_prefix(self):
        result = _try_parse_dict('text before {"key": "value"}')
        self.assertEqual(result, {"key": "value"})

    def test_empty_string_returns_none(self):
        result = _try_parse_dict("")
        self.assertIsNone(result)

    def test_no_json_returns_none(self):
        result = _try_parse_dict("no json here")
        self.assertIsNone(result)


class ValidatePlanShapeEdgeCasesTests(unittest.TestCase):
    """Edge case tests for validation."""

    def test_extra_keys_may_be_stripped(self):
        plan = _valid_plan(extra_field="test")
        result = _validate_plan_shape(plan)
        # normalize_plan may strip extra keys; just verify core fields survive
        self.assertEqual(result["intent"], "probe")
        self.assertEqual(result["query"], "laptop")

    def test_complex_plan_with_multiple_steps(self):
        steps = [
            {"tool": "search", "args": {"query": "laptop"}},
            {"tool": "probe", "args": {"query": "laptop"}},
        ]
        plan = _valid_plan(steps=steps)
        result = _validate_plan_shape(plan)
        self.assertEqual(len(result["steps"]), 2)

    def test_plan_with_minimal_valid_fields(self):
        plan = {"intent": "error", "query": "", "steps": []}
        result = _validate_plan_shape(plan)
        self.assertEqual(result["intent"], "error")


if __name__ == "__main__":
    unittest.main()
