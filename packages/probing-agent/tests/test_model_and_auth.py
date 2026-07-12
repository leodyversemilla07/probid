"""Unit tests for model resolver and auth storage."""

import json
import os
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from probid_probing_agent.core.auth_storage import (
    get_api_key,
    has_api_key,
    list_providers,
    remove_api_key,
    set_api_key,
)
from probid_probing_agent.core.model_resolver import (
    resolve_default_model,
    resolve_default_temperature,
)

# ── Model resolver tests ──


class ResolveDefaultModelTests(unittest.TestCase):
    def test_defaults_to_minimax(self):
        with patch.dict(os.environ, {}, clear=True):
            self.assertEqual(resolve_default_model(), "minimax-m2.5-free")

    def test_uses_probid_ai_model_env(self):
        with patch.dict(os.environ, {"PROBID_AI_MODEL": "gpt-4"}):
            self.assertEqual(resolve_default_model(), "gpt-4")

    def test_uses_openai_model_env(self):
        with patch.dict(os.environ, {"OPENAI_MODEL": "gpt-3.5-turbo"}, clear=False):
            # Remove PROBID_AI_MODEL if set
            env = os.environ.copy()
            env.pop("PROBID_AI_MODEL", None)
            with patch.dict(os.environ, env, clear=True):
                self.assertEqual(resolve_default_model(), "gpt-3.5-turbo")

    def test_probid_ai_model_takes_precedence(self):
        with patch.dict(os.environ, {"PROBID_AI_MODEL": "claude-3", "OPENAI_MODEL": "gpt-4"}):
            self.assertEqual(resolve_default_model(), "claude-3")


class ResolveDefaultTemperatureTests(unittest.TestCase):
    def test_defaults_to_07(self):
        with patch.dict(os.environ, {}, clear=True):
            self.assertEqual(resolve_default_temperature(), 0.7)

    def test_uses_env_var(self):
        with patch.dict(os.environ, {"PROBID_AI_TEMPERATURE": "0.5"}):
            self.assertEqual(resolve_default_temperature(), 0.5)

    def test_invalid_value_returns_default(self):
        with patch.dict(os.environ, {"PROBID_AI_TEMPERATURE": "not-a-number"}):
            self.assertEqual(resolve_default_temperature(), 0.7)

    def test_negative_value_returns_default(self):
        with patch.dict(os.environ, {"PROBID_AI_TEMPERATURE": "-1.0"}):
            self.assertEqual(resolve_default_temperature(), 0.7)

    def test_value_above_2_returns_default(self):
        with patch.dict(os.environ, {"PROBID_AI_TEMPERATURE": "3.0"}):
            self.assertEqual(resolve_default_temperature(), 0.7)

    def test_boundary_values(self):
        with patch.dict(os.environ, {"PROBID_AI_TEMPERATURE": "0.0"}):
            self.assertEqual(resolve_default_temperature(), 0.0)
        with patch.dict(os.environ, {"PROBID_AI_TEMPERATURE": "2.0"}):
            self.assertEqual(resolve_default_temperature(), 2.0)

    def test_custom_default(self):
        with patch.dict(os.environ, {}, clear=True):
            self.assertEqual(resolve_default_temperature(default=1.0), 1.0)


# ── Auth storage tests ──


class AuthStorageTests(unittest.TestCase):
    def setUp(self):
        self._tmpdir = tempfile.mkdtemp()
        self._env_patcher = patch.dict(os.environ, {"PROBID_HOME": self._tmpdir})
        self._env_patcher.start()

    def tearDown(self):
        self._env_patcher.stop()
        # Clean up temp dir
        import shutil

        shutil.rmtree(self._tmpdir, ignore_errors=True)

    def test_get_api_key_returns_none_when_no_file(self):
        result = get_api_key("openai")
        self.assertIsNone(result)

    def test_set_and_get_api_key(self):
        set_api_key("openai", "sk-test-key")
        result = get_api_key("openai")
        self.assertEqual(result, "sk-test-key")

    def test_set_api_key_stores_as_dict(self):
        set_api_key("anthropic", "sk-ant-key")
        auth_path = Path(self._tmpdir) / "auth.json"
        with open(auth_path) as f:
            data = json.load(f)
        self.assertEqual(data["anthropic"]["key"], "sk-ant-key")
        self.assertEqual(data["anthropic"]["type"], "api_key")

    def test_remove_api_key(self):
        set_api_key("openai", "sk-test-key")
        remove_api_key("openai")
        result = get_api_key("openai")
        self.assertIsNone(result)

    def test_remove_nonexistent_key_is_noop(self):
        remove_api_key("nonexistent")  # Should not raise

    def test_list_providers(self):
        set_api_key("openai", "key1")
        set_api_key("anthropic", "key2")
        providers = list_providers()
        self.assertIn("openai", providers)
        self.assertIn("anthropic", providers)

    def test_list_providers_empty(self):
        providers = list_providers()
        self.assertEqual(providers, [])

    def test_has_api_key(self):
        self.assertFalse(has_api_key("openai"))
        set_api_key("openai", "sk-test")
        self.assertTrue(has_api_key("openai"))

    def test_get_api_key_env_var_takes_priority(self):
        set_api_key("openai", "file-key")
        with patch.dict(os.environ, {"OPENAI_API_KEY": "env-key"}):
            result = get_api_key("openai")
            self.assertEqual(result, "env-key")

    def test_get_api_key_provider_specific_env(self):
        with patch.dict(os.environ, {"ANTHROPIC_API_KEY": "ant-env-key"}):
            result = get_api_key("anthropic")
            self.assertEqual(result, "ant-env-key")

    def test_get_api_key_opencode_fallback_to_openai_env(self):
        with patch.dict(os.environ, {"OPENAI_API_KEY": "openai-key"}, clear=False):
            env = os.environ.copy()
            env.pop("OPENCODE_API_KEY", None)
            with patch.dict(os.environ, env, clear=True):
                os.environ["OPENAI_API_KEY"] = "openai-key"
                result = get_api_key("opencode")
                self.assertEqual(result, "openai-key")

    def test_get_api_key_strips_whitespace(self):
        set_api_key(" openai ", "sk-test")
        result = get_api_key(" OpenAI ")
        self.assertEqual(result, "sk-test")

    def test_auth_file_is_created_with_restrictive_permissions(self):
        set_api_key("openai", "sk-test")
        auth_path = Path(self._tmpdir) / "auth.json"
        self.assertTrue(auth_path.exists())
        # Check file is readable by owner only (on Unix)
        if os.name != "nt":  # Skip on Windows
            mode = auth_path.stat().st_mode & 0o777
            self.assertEqual(mode, 0o600)

    def test_malformed_auth_file_raises(self):
        auth_path = Path(self._tmpdir) / "auth.json"
        auth_path.write_text("not json {{{", encoding="utf-8")
        with self.assertRaises(ValueError) as ctx:
            get_api_key("openai")
        self.assertIn("Malformed", str(ctx.exception))

    def test_set_api_key_overwrites_existing(self):
        set_api_key("openai", "old-key")
        set_api_key("openai", "new-key")
        result = get_api_key("openai")
        self.assertEqual(result, "new-key")


if __name__ == "__main__":
    unittest.main()
