"""Session state and logging for the probid probing agent harness."""

from __future__ import annotations

from pathlib import Path
from typing import Any

from probid_agent.agent_loop import BaseAgentSession
from probid_agent.session_logger import JsonlTurnLogger
from probid_probing_agent.core.followup_handlers import (
    build_audit_followup_response,
    build_explain_response,
    build_export_followup_response,
    dispatch_followup,
    split_context_items,
)


class ProbidAgentSession(BaseAgentSession):
    """Minimal in-memory session state for the probing harness.

    This is intentionally small: it tracks message history, turn IDs, tool traces,
    queue placeholders, and lightweight event subscribers so the runtime can evolve
    toward fuller tool-calling/state-management behavior without a rewrite.
    """

    def __init__(self, *args, **kwargs):
        super().__init__(*args, **kwargs)
        self.investigation_context: dict[str, str] = {}
        self.export_artifacts: list[dict[str, Any]] = []
        self.restore_from_messages()

    def restore_from_messages(self) -> None:
        """Rebuild lightweight investigation memory from persisted assistant turns."""
        context: dict[str, str] = {}
        tool_trace: list[dict[str, Any]] = []
        for message in self.messages:
            if message.get("role") != "assistant":
                continue
            content = message.get("content")
            if not isinstance(content, dict):
                continue
            context = self._update_investigation_context(context, content)
            trace = content.get("tool_trace", []) or []
            if isinstance(trace, list):
                tool_trace = list(trace)
        self.investigation_context = context
        self.tool_trace = tool_trace

    def restore_from_rows(self, rows: list[dict[str, Any]]) -> None:
        """Rebuild investigation memory plus export metadata from persisted rows."""
        self.restore_from_messages()
        self.export_artifacts = []
        context = dict(self.investigation_context)
        for row in rows:
            if row.get("type") != "export_artifact":
                continue
            self.export_artifacts.append(dict(row))
            context = self._update_export_context(context, row)
        self.investigation_context = context

    def prompt(self, user_input: str, runtime: Any) -> dict[str, Any]:
        turn_id = self.new_turn_id()
        steering = self._drain_steering()
        follow_up = self._drain_follow_up()
        self._emit_queue_update()

        working_context = dict(self.investigation_context)
        for item in steering:
            working_context.update(self._parse_context_hint(item))

        effective_input = user_input
        context_block = self._format_context_block(working_context)
        if context_block:
            effective_input = context_block + "\n\n" + effective_input
        if steering:
            effective_input = effective_input + "\n\n[Queued steering]\n" + "\n".join(f"- {item}" for item in steering)
        if follow_up:
            effective_input = (
                effective_input + "\n\n[Queued follow-up]\n" + "\n".join(f"- {item}" for item in follow_up)
            )

        self.is_streaming = True
        self.messages.append({"role": "user", "content": user_input, "turn_id": turn_id})
        self._emit(
            {
                "type": "turn_start",
                "turn_id": turn_id,
                "user_input": user_input,
                "queued_steering": steering,
                "queued_follow_up": follow_up,
            }
        )

        response = self._maybe_handle_explanatory_followup(user_input, working_context)
        try:
            if response is None:
                response = runtime.provider.handle(effective_input, runtime)
        finally:
            self.is_streaming = False

        self.tool_trace = list(response.get("tool_trace", []))
        self.investigation_context = self._update_investigation_context(working_context, response)
        self.messages.append(
            {
                "role": "assistant",
                "content": response,
                "turn_id": turn_id,
            }
        )
        response["turn_id"] = turn_id
        response["session_id"] = self.session_id
        response["state"] = self.snapshot_state()
        response["queue_applied"] = {
            "steering": steering,
            "follow_up": follow_up,
        }
        response["investigation_context"] = dict(self.investigation_context)
        self._emit(
            {
                "type": "turn_end",
                "turn_id": turn_id,
                "response": response,
                "tool_trace": self.tool_trace,
            }
        )
        return response

    def _split_context_items(self, value: str, limit: int | None = None) -> list[str]:
        return split_context_items(value, limit)

    def _summary_findings(self, *lines: str) -> list[dict[str, str]]:
        return [{"summary": line} for line in lines if line]

    def _explain_response(
        self,
        *,
        query: str,
        assumption: str | list[str],
        evidence: list[str] | None = None,
        findings: list[dict[str, Any]] | None = None,
        caveats: list[str] | None = None,
        next_actions: list[str] | None = None,
        export: dict[str, Any] | None = None,
    ) -> dict[str, Any]:
        return build_explain_response(
            query=query,
            assumption=assumption,
            evidence=evidence,
            findings=findings,
            caveats=caveats,
            next_actions=next_actions,
            export=export,
        )

    def _export_followup_response(
        self,
        *,
        query: str,
        assumption: str,
        evidence: list[str],
        findings_lines: list[str],
        caveats: list[str],
        next_actions: list[str],
        export_format: str,
        export_content: Any,
    ) -> dict[str, Any]:
        return build_export_followup_response(
            query=query,
            assumption=assumption,
            evidence=evidence,
            findings_lines=findings_lines,
            caveats=caveats,
            next_actions=next_actions,
            export_format=export_format,
            export_content=export_content,
        )

    def _audit_followup_response(
        self,
        *,
        query: str,
        assumption: str,
        findings_lines: list[str],
        export: dict[str, Any] | None = None,
    ) -> dict[str, Any]:
        return build_audit_followup_response(
            query=query,
            assumption=assumption,
            findings_lines=findings_lines,
            export=export,
        )

    def _update_export_context(self, base_context: dict[str, str], artifact: dict[str, Any]) -> dict[str, str]:
        context = {k: v for k, v in base_context.items() if v}
        export_format = str(artifact.get("export_format", "")).strip()
        output_path = str(artifact.get("output_path", "")).strip()
        destination = str(artifact.get("destination", "")).strip()
        query = str(artifact.get("query", "")).strip()
        if export_format:
            context["last_export_format"] = export_format
        if output_path:
            context["last_export_path"] = output_path
        if destination:
            context["last_export_destination"] = destination
        if query:
            context["last_export_query"] = query
        recent = list(self.export_artifacts[-5:])
        if recent:
            labels = []
            for item in recent:
                fmt = str(item.get("export_format", "unknown")).strip() or "unknown"
                dest = str(item.get("destination", "stdout")).strip() or "stdout"
                path = str(item.get("output_path", "")).strip()
                labels.append(f"{fmt}:{path or dest}")
            context["recent_exports"] = " || ".join(labels)
        return context

    def remember_export_artifact(self, artifact: dict[str, Any]) -> None:
        self.export_artifacts.append(dict(artifact))
        self.investigation_context = self._update_export_context(self.investigation_context, artifact)

    def _followup_memory(self, context: dict[str, str]) -> dict[str, Any]:
        query = context.get("query", "")
        top_summary = context.get("top_finding_summary", "")
        second_summary = context.get("second_finding_summary", "")
        top_evidence = context.get("top_finding_evidence", "")
        last_caveats = context.get("last_caveats", "")
        last_evidence = context.get("last_evidence", "")
        last_next_actions = context.get("last_next_actions", "")
        return {
            "query": query,
            "top_summary": top_summary,
            "second_summary": second_summary,
            "top_evidence": top_evidence,
            "last_caveats": last_caveats,
            "last_evidence": last_evidence,
            "last_next_actions": last_next_actions,
            "top_evidence_items": split_context_items(top_evidence),
            "evidence_items": split_context_items(last_evidence),
            "caveat_items": split_context_items(last_caveats),
            "next_items": split_context_items(last_next_actions),
            "top_ref_id": context.get("top_ref_id", ""),
            "last_export_format": context.get("last_export_format", ""),
            "last_export_path": context.get("last_export_path", ""),
            "last_export_destination": context.get("last_export_destination", ""),
            "recent_exports": split_context_items(context.get("recent_exports", "")),
            "last_export_artifact": dict(self.export_artifacts[-1]) if self.export_artifacts else None,
        }

    def _maybe_handle_explanatory_followup(
        self,
        user_input: str,
        context: dict[str, str],
    ) -> dict[str, Any] | None:
        prompt = (user_input or "").strip().lower()
        memory = self._followup_memory(context)
        return dispatch_followup(prompt, memory)

    def _format_context_block(self, context: dict[str, str]) -> str:
        lines = []
        for key in (
            "agency",
            "supplier",
            "query",
            "last_intent",
            "ref_id",
            "top_ref_id",
            "top_supplier",
            "ref_candidates",
            "supplier_candidates",
        ):
            value = context.get(key, "").strip()
            if value:
                lines.append(f"- {key}: {value}")
        if not lines:
            return ""
        return "[Session context]\n" + "\n".join(lines)

    def _parse_context_hint(self, text: str) -> dict[str, str]:
        hint = (text or "").strip()
        lower = hint.lower()
        if not hint:
            return {}

        if lower.startswith("focus on "):
            value = hint[9:].strip()
            if value.isupper() and len(value.split()) <= 6:
                return {"agency": value}
            return {"query": value}
        if lower.startswith("focus "):
            value = hint[6:].strip()
            if value.isupper() and len(value.split()) <= 6:
                return {"agency": value}
            return {"query": value}
        if lower.startswith("check "):
            value = hint[6:].strip().strip('"')
            if value.isupper() and len(value.split()) <= 6:
                return {"supplier": value}
        return {}

    def _update_investigation_context(
        self,
        base_context: dict[str, str],
        response: dict[str, Any],
    ) -> dict[str, str]:
        context = {k: v for k, v in base_context.items() if v}
        intent = str(response.get("intent", "")).strip()
        query = str(response.get("query", "")).strip()
        if intent:
            context["last_intent"] = intent
        if query:
            context["query"] = query
        findings = response.get("findings", []) or []
        evidence = response.get("evidence", []) or []
        caveats = response.get("caveats", []) or []
        should_promote_findings = intent != "explain" or bool(response.get("tool_trace"))
        if findings and should_promote_findings:
            top = findings[0]
            top_summary = top.get("summary", "") if isinstance(top, dict) else str(top)
            if top_summary:
                context["top_finding_summary"] = str(top_summary)
            if len(findings) > 1:
                second = findings[1]
                second_summary = second.get("summary", "") if isinstance(second, dict) else str(second)
                if second_summary:
                    context["second_finding_summary"] = str(second_summary)
            top_evidence = top.get("evidence", {}) if isinstance(top, dict) else {}
            if isinstance(top_evidence, dict) and top_evidence:
                context["top_finding_evidence"] = " || ".join(f"{k}={v}" for k, v in top_evidence.items())
        if evidence:
            context["last_evidence"] = " || ".join(str(item) for item in evidence[:8])
        if caveats:
            context["last_caveats"] = " || ".join(str(item) for item in caveats[:8])
        next_actions = response.get("next_actions", []) or []
        if next_actions:
            context["last_next_actions"] = " || ".join(str(item) for item in next_actions[:8])

        for step in response.get("tool_trace", []) or []:
            args = step.get("args", {}) or {}
            tool = step.get("tool", "")
            payload = step.get("payload")
            if tool == "probe":
                if args.get("agency"):
                    context["agency"] = str(args["agency"])
                if args.get("query"):
                    context["query"] = str(args["query"])
                if isinstance(payload, dict):
                    findings = payload.get("findings", []) or []
                    ref_candidates: list[str] = []
                    supplier_candidates: list[str] = []
                    for finding in findings:
                        for ref in finding.get("refs", []) or []:
                            if ref and ref not in ref_candidates:
                                ref_candidates.append(str(ref))
                        evidence = finding.get("evidence", {}) or {}
                        supplier_name = evidence.get("supplier")
                        if supplier_name and supplier_name not in supplier_candidates:
                            supplier_candidates.append(str(supplier_name))
                    if ref_candidates:
                        context["top_ref_id"] = ref_candidates[0]
                        context["ref_candidates"] = ",".join(ref_candidates[:5])
                    if supplier_candidates:
                        context["top_supplier"] = supplier_candidates[0]
                        context["supplier_candidates"] = "|".join(supplier_candidates[:5])
            elif tool == "awards":
                if args.get("agency"):
                    context["agency"] = str(args["agency"])
                if args.get("supplier"):
                    context["supplier"] = str(args["supplier"])
                if isinstance(payload, list) and payload:
                    ref_candidates = [
                        str(item.get("ref_no")) for item in payload if isinstance(item, dict) and item.get("ref_no")
                    ]
                    supplier_candidates = [
                        str(item.get("supplier")) for item in payload if isinstance(item, dict) and item.get("supplier")
                    ]
                    if ref_candidates:
                        deduped_refs = list(dict.fromkeys(ref_candidates))
                        context["top_ref_id"] = deduped_refs[0]
                        context["ref_candidates"] = ",".join(deduped_refs[:5])
                    if supplier_candidates:
                        deduped_suppliers = list(dict.fromkeys(supplier_candidates))
                        context["top_supplier"] = deduped_suppliers[0]
                        context["supplier_candidates"] = "|".join(deduped_suppliers[:5])
            elif tool == "supplier":
                if args.get("name"):
                    context["supplier"] = str(args["name"])
            elif tool == "network":
                if args.get("supplier_name"):
                    context["supplier"] = str(args["supplier_name"])
            elif tool == "agency":
                if args.get("name"):
                    context["agency"] = str(args["name"])
            elif tool == "split":
                if args.get("agency"):
                    context["agency"] = str(args["agency"])
            elif tool == "overprice":
                if args.get("category"):
                    context["query"] = str(args["category"])
            elif tool == "detail":
                if args.get("ref_id"):
                    context["ref_id"] = str(args["ref_id"])
                    context["top_ref_id"] = str(args["ref_id"])
                    context["ref_candidates"] = str(args["ref_id"])

        return context


class AgentSessionLogger(JsonlTurnLogger):
    def __init__(self, path: Path | None = None):
        super().__init__(path or (Path.home() / ".probid" / "agent-sessions.jsonl"))
