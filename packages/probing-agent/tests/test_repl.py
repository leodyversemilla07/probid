"""Unit tests for the REPL (interactive agent harness)."""

import unittest
from unittest.mock import MagicMock, patch

from probid_probing_agent.modes.interactive.repl import (
    REPL_COMMANDS,
    _print_banner,
    _print_help,
    run_agent_repl,
)


class REPLConstantsTests(unittest.TestCase):
    def test_commands_list_is_nonempty(self):
        self.assertTrue(len(REPL_COMMANDS) > 0)

    def test_help_command_exists(self):
        self.assertIn("/help", REPL_COMMANDS)

    def test_exit_command_exists(self):
        self.assertIn("/exit", REPL_COMMANDS)

    def test_json_command_exists(self):
        self.assertIn("/json", REPL_COMMANDS)

    def test_reset_command_exists(self):
        self.assertIn("/reset", REPL_COMMANDS)


class PrintHelpTests(unittest.TestCase):
    @patch("probid_probing_agent.modes.interactive.repl.click")
    def test_print_help_outputs_commands(self, mock_click):
        _print_help()
        mock_click.echo.assert_called_once()
        output = mock_click.echo.call_args[0][0]
        self.assertIn("/help", output)
        self.assertIn("/exit", output)


class PrintBannerTests(unittest.TestCase):
    @patch("probid_probing_agent.modes.interactive.repl.display")
    def test_print_banner_calls_console(self, mock_display):
        _print_banner()
        mock_display.console.print.assert_called_once()


class RunAgentReplTests(unittest.TestCase):
    def _make_runtime(self):
        runtime = MagicMock()
        runtime.system_prompt = "System prompt"
        runtime.available_tools.return_value = ["probe", "search"]
        runtime.handle_input.return_value = {
            "intent": "probe",
            "query": "laptop",
            "findings": [{"reason_code": "R1", "summary": "Test finding"}],
            "next_actions": ["probid search laptop"],
        }
        runtime.session.snapshot_state.return_value = {
            "session_id": "test-session",
            "queued_steering": None,
            "queued_follow_up": None,
        }
        return runtime

    @patch("probid_probing_agent.modes.interactive.repl.click")
    @patch("probid_probing_agent.modes.interactive.repl.display")
    def test_exit_command(self, mock_display, mock_click):
        runtime = self._make_runtime()
        mock_click.prompt.side_effect = EOFError()
        run_agent_repl(runtime)
        mock_click.echo.assert_any_call("\nBye.")

    @patch("probid_probing_agent.modes.interactive.repl.click")
    @patch("probid_probing_agent.modes.interactive.repl.display")
    def test_help_command(self, mock_display, mock_click):
        runtime = self._make_runtime()
        mock_click.prompt.side_effect = ["/help", EOFError()]
        run_agent_repl(runtime)
        help_calls = [c for c in mock_click.echo.call_args_list if "Commands:" in str(c)]
        self.assertTrue(len(help_calls) > 0)

    @patch("probid_probing_agent.modes.interactive.repl.click")
    @patch("probid_probing_agent.modes.interactive.repl.display")
    def test_json_toggle(self, mock_display, mock_click):
        runtime = self._make_runtime()
        mock_click.prompt.side_effect = ["/json", "/json", EOFError()]
        run_agent_repl(runtime)
        json_calls = [c for c in mock_click.echo.call_args_list if "json_mode=" in str(c)]
        self.assertEqual(len(json_calls), 2)

    @patch("probid_probing_agent.modes.interactive.repl.click")
    @patch("probid_probing_agent.modes.interactive.repl.display")
    def test_why_toggle(self, mock_display, mock_click):
        runtime = self._make_runtime()
        mock_click.prompt.side_effect = ["/why", EOFError()]
        run_agent_repl(runtime)
        why_calls = [c for c in mock_click.echo.call_args_list if "why_mode=" in str(c)]
        self.assertTrue(len(why_calls) > 0)

    @patch("probid_probing_agent.modes.interactive.repl.click")
    @patch("probid_probing_agent.modes.interactive.repl.display")
    def test_prompt_command(self, mock_display, mock_click):
        runtime = self._make_runtime()
        mock_click.prompt.side_effect = ["/prompt", EOFError()]
        run_agent_repl(runtime)
        mock_click.echo.assert_any_call("System prompt")

    @patch("probid_probing_agent.modes.interactive.repl.click")
    @patch("probid_probing_agent.modes.interactive.repl.display")
    def test_tools_command(self, mock_display, mock_click):
        runtime = self._make_runtime()
        mock_click.prompt.side_effect = ["/tools", EOFError()]
        run_agent_repl(runtime)
        tool_calls = [c for c in mock_click.echo.call_args_list if "probe" in str(c)]
        self.assertTrue(len(tool_calls) > 0)

    @patch("probid_probing_agent.modes.interactive.repl.click")
    @patch("probid_probing_agent.modes.interactive.repl.display")
    def test_mode_command(self, mock_display, mock_click):
        runtime = self._make_runtime()
        mock_click.prompt.side_effect = ["/mode", EOFError()]
        run_agent_repl(runtime)
        mode_calls = [c for c in mock_click.echo.call_args_list if "mode=interactive" in str(c)]
        self.assertTrue(len(mode_calls) > 0)

    @patch("probid_probing_agent.modes.interactive.repl.click")
    @patch("probid_probing_agent.modes.interactive.repl.display")
    def test_steer_command(self, mock_display, mock_click):
        runtime = self._make_runtime()
        mock_click.prompt.side_effect = ["/steer focus on NCR", EOFError()]
        run_agent_repl(runtime)
        runtime.session.steer.assert_called_once_with("focus on NCR")

    @patch("probid_probing_agent.modes.interactive.repl.click")
    @patch("probid_probing_agent.modes.interactive.repl.display")
    def test_followup_command(self, mock_display, mock_click):
        runtime = self._make_runtime()
        mock_click.prompt.side_effect = ["/followup what about DepEd?", EOFError()]
        run_agent_repl(runtime)
        runtime.session.follow_up.assert_called_once_with("what about DepEd?")

    @patch("probid_probing_agent.modes.interactive.repl.click")
    @patch("probid_probing_agent.modes.interactive.repl.display")
    def test_reset_command(self, mock_display, mock_click):
        runtime = self._make_runtime()
        mock_click.prompt.side_effect = ["/reset", EOFError()]
        run_agent_repl(runtime)
        runtime.new_session.assert_called()

    @patch("probid_probing_agent.modes.interactive.repl.click")
    @patch("probid_probing_agent.modes.interactive.repl.display")
    def test_empty_input_skipped(self, mock_display, mock_click):
        runtime = self._make_runtime()
        mock_click.prompt.side_effect = ["", "  ", EOFError()]
        run_agent_repl(runtime)
        runtime.handle_input.assert_not_called()

    @patch("probid_probing_agent.modes.interactive.repl.click")
    @patch("probid_probing_agent.modes.interactive.repl.display")
    def test_query_calls_handle_input(self, mock_display, mock_click):
        runtime = self._make_runtime()
        mock_click.prompt.side_effect = ["laptop", EOFError()]
        run_agent_repl(runtime)
        runtime.handle_input.assert_called_once_with("laptop")

    @patch("probid_probing_agent.modes.interactive.repl.click")
    @patch("probid_probing_agent.modes.interactive.repl.display")
    def test_findings_displayed(self, mock_display, mock_click):
        runtime = self._make_runtime()
        mock_click.prompt.side_effect = ["laptop", EOFError()]
        run_agent_repl(runtime)
        success_calls = [c for c in mock_display.success.call_args_list if "R1" in str(c)]
        self.assertTrue(len(success_calls) > 0)

    @patch("probid_probing_agent.modes.interactive.repl.click")
    @patch("probid_probing_agent.modes.interactive.repl.display")
    def test_json_mode_outputs_json(self, mock_display, mock_click):
        runtime = self._make_runtime()
        mock_click.prompt.side_effect = ["/json", "laptop", EOFError()]
        run_agent_repl(runtime)
        json_calls = [c for c in mock_click.echo.call_args_list if "intent" in str(c)]
        self.assertTrue(len(json_calls) > 0)

    @patch("probid_probing_agent.modes.interactive.repl.click")
    @patch("probid_probing_agent.modes.interactive.repl.display")
    def test_keyboard_interrupt_exits(self, mock_display, mock_click):
        runtime = self._make_runtime()
        mock_click.prompt.side_effect = KeyboardInterrupt()
        run_agent_repl(runtime)
        mock_click.echo.assert_any_call("\nBye.")


if __name__ == "__main__":
    unittest.main()
