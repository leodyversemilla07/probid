"""Explanatory follow-up handlers for the probid probing agent session.

Each handler is a callable that receives a normalized prompt string and a memory
dict, and returns a response dict if it matches, or None to pass to the next handler.
Handlers are grouped into categories: explanation, style, artifact, and export audit.
"""

from __future__ import annotations

import re
from typing import Any

# ── Re-export format aliases ──

REEXPORT_FORMAT_ALIASES: dict[str, set[str]] = {
    "json": {
        "re-export the last json export",
        "re-export last json export",
        "re-export the last json artifact",
    },
    "markdown": {
        "re-export the last markdown report",
        "re-export last markdown report",
        "re-export the last markdown export",
    },
    "csv": {
        "re-export the last csv summary",
        "re-export last csv summary",
        "re-export the last csv export",
    },
    "timeline": {"re-export the last case timeline", "re-export last case timeline"},
    "findings_table": {
        "re-export the last findings table",
        "re-export last findings table",
    },
    "handoff": {
        "re-export the last handoff note",
        "re-export last handoff note",
        "re-export the last analyst handoff",
    },
    "case_summary": {"re-export the last case summary", "re-export last case summary"},
}


# ── Shared helpers ──


def split_context_items(value: str, limit: int | None = None) -> list[str]:
    """Split a ' || '-delimited context string into a list."""
    items: list[str] = [item for item in (value or "").split(" || ") if item]
    return items[:limit] if limit is not None else items


def summary_findings(*lines: str) -> list[dict[str, str]]:
    """Build a findings list from summary lines."""
    return [{"summary": line} for line in lines if line]


def prompt_is(prompt: str, *variants: str) -> bool:
    """Check if a prompt matches any variant with lightweight normalization."""
    normalized_prompt = _normalize_prompt(prompt)
    for variant in variants:
        normalized_variant = _normalize_prompt(variant)
        if not normalized_variant:
            continue
        if normalized_prompt == normalized_variant:
            return True
        if normalized_prompt.startswith(f"{normalized_variant} "):
            return True
    return False


def _normalize_prompt(value: str) -> str:
    normalized = re.sub(r"\s+", " ", (value or "").strip().lower())
    return normalized.rstrip("?.!")


def build_explain_response(
    *,
    query: str,
    assumption: str | list[str],
    evidence: list[str] | None = None,
    findings: list[dict[str, Any]] | None = None,
    caveats: list[str] | None = None,
    next_actions: list[str] | None = None,
    export: dict[str, Any] | None = None,
) -> dict[str, Any]:
    """Build a standard 'explain' intent response envelope."""
    assumptions = [assumption] if isinstance(assumption, str) else list(assumption)
    response: dict[str, Any] = {
        "intent": "explain",
        "query": query,
        "assumptions": assumptions,
        "evidence": evidence or [],
        "findings": findings or [],
        "caveats": caveats or [],
        "next_actions": next_actions or [],
        "tool_trace": [],
    }
    if export is not None:
        response["export"] = export
    return response


def build_export_followup_response(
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
    """Build an export-oriented follow-up response."""
    return build_explain_response(
        query=query,
        assumption=assumption,
        evidence=evidence,
        findings=summary_findings(*findings_lines),
        caveats=caveats,
        next_actions=next_actions,
        export={"format": export_format, "content": export_content},
    )


def build_audit_followup_response(
    *,
    query: str,
    assumption: str,
    findings_lines: list[str],
    export: dict[str, Any] | None = None,
) -> dict[str, Any]:
    """Build an export-audit follow-up response."""
    return build_explain_response(
        query=query,
        assumption=assumption,
        findings=summary_findings(*findings_lines),
        next_actions=[],
        export=export,
    )


def resolve_export_artifact_for_prompt(
    prompt: str, last_export_artifact: dict[str, Any] | None
) -> dict[str, Any] | None:
    """Resolve whether a prompt should trigger re-export of a stored artifact."""
    if not isinstance(last_export_artifact, dict):
        return None
    export_format = str(last_export_artifact.get("export_format", "")).strip().lower()
    if prompt_is(
        prompt,
        "re-export the last artifact",
        "re-export last artifact",
        "re-export the last structured artifact",
    ):
        return last_export_artifact
    if prompt in REEXPORT_FORMAT_ALIASES.get(export_format, set()):
        return last_export_artifact
    return None


# ── Explanation handlers ──


def handle_explanation_followup(prompt: str, memory: dict[str, Any]) -> dict[str, Any] | None:
    """Handle follow-up prompts that ask for explanation of prior findings."""
    query = memory["query"]
    top_summary = memory["top_summary"]
    second_summary = memory["second_summary"]
    top_evidence = memory["top_evidence"]
    last_caveats = memory["last_caveats"]
    last_evidence = memory["last_evidence"]
    last_next_actions = memory["last_next_actions"]
    top_evidence_items = memory["top_evidence_items"]
    evidence_items = memory["evidence_items"]
    caveat_items = memory["caveat_items"]
    next_items = memory["next_items"]
    top_ref_id = memory["top_ref_id"]

    if (
        prompt_is(
            prompt,
            "explain the top finding",
            "explain top finding",
            "what does the top finding mean?",
        )
        and top_summary
    ):
        return build_explain_response(
            query=query,
            assumption=[
                "Explanation is based on the last completed investigation turn.",
                "This summarizes heuristics, not legal conclusions.",
            ],
            evidence=top_evidence_items,
            findings=summary_findings(top_summary),
            caveats=caveat_items,
            next_actions=[f'probid probe "{query}" --why' if query else 'probid probe "<query>" --why'],
        )

    if prompt_is(
        prompt,
        "what evidence supports that?",
        "what evidence supports the top finding?",
    ) and (top_evidence or last_evidence):
        return build_explain_response(
            query=query,
            assumption="Evidence is replayed from the last completed investigation turn.",
            evidence=top_evidence_items or evidence_items,
            findings=summary_findings(top_summary),
            caveats=caveat_items,
            next_actions=[f"probid detail {top_ref_id}"] if top_ref_id else [],
        )

    if prompt_is(prompt, "what are the caveats?", "what caveats apply?") and last_caveats:
        return build_explain_response(
            query=query,
            assumption="Caveats are replayed from the last completed investigation turn.",
            evidence=evidence_items,
            findings=summary_findings(top_summary),
            caveats=caveat_items,
            next_actions=[f'probid probe "{query}" --min-confidence high'] if query else [],
        )

    if prompt_is(
        prompt,
        "summarize the last result simply",
        "summarize the last result",
        "summarize simply",
    ) and (top_summary or last_evidence):
        simple = top_summary or "Last result summarized from the prior investigation turn."
        return build_explain_response(
            query=query,
            assumption="Plain-language summary is derived from the last completed investigation turn.",
            evidence=evidence_items[:3],
            findings=summary_findings(simple),
            caveats=caveat_items,
            next_actions=[f'probid probe "{query}" --why'] if query else [],
        )

    if prompt_is(prompt, "compare the top two findings", "compare top two findings") and top_summary and second_summary:
        return build_explain_response(
            query=query,
            assumption="Comparison is based on the ranked findings from the last investigation turn.",
            evidence=top_evidence_items or evidence_items[:3],
            findings=summary_findings(f"Top finding: {top_summary}", f"Second finding: {second_summary}"),
            caveats=caveat_items,
            next_actions=next_items[:2],
        )

    if (
        prompt_is(
            prompt,
            "show only the caveats for the top finding",
            "top finding caveats",
        )
        and last_caveats
    ):
        return build_explain_response(
            query=query,
            assumption="Caveats reflect the last completed investigation turn.",
            evidence=[],
            findings=summary_findings(top_summary),
            caveats=caveat_items,
            next_actions=next_items[:1],
        )

    if (
        prompt_is(
            prompt,
            "which finding is strongest?",
            "which finding is strongest",
            "strongest finding?",
        )
        and top_summary
    ):
        return build_explain_response(
            query=query,
            assumption="Strength follows the current ranking in the last investigation turn.",
            evidence=top_evidence_items,
            findings=summary_findings(f"Strongest current finding: {top_summary}"),
            caveats=caveat_items[:2],
            next_actions=next_items[:1],
        )

    if (
        prompt_is(
            prompt,
            "what should i check next?",
            "what should i check next",
            "next checks?",
        )
        and last_next_actions
    ):
        return build_explain_response(
            query=query,
            assumption="Next checks are replayed from the prior investigation turn.",
            evidence=evidence_items[:2],
            findings=summary_findings(top_summary),
            caveats=caveat_items[:2],
            next_actions=next_items,
        )

    return None


# ── Style handlers ──


def handle_style_followup(prompt: str, memory: dict[str, Any]) -> dict[str, Any] | None:
    """Handle follow-up prompts that ask for reformatting or restyling prior results."""
    query = memory["query"]
    top_summary = memory["top_summary"]
    last_next_actions = memory["last_next_actions"]
    top_evidence_items = memory["top_evidence_items"]
    evidence_items = memory["evidence_items"]
    caveat_items = memory["caveat_items"]
    next_items = memory["next_items"]

    if prompt_is(prompt, "make that more concise", "be more concise", "shorter version") and top_summary:
        concise = top_summary.split(".")[0].strip() or top_summary
        return build_explain_response(
            query=query,
            assumption="Concise phrasing is derived from the last completed investigation turn.",
            evidence=top_evidence_items[:2],
            findings=summary_findings(concise),
            caveats=caveat_items[:1],
            next_actions=next_items[:1],
        )

    if (
        prompt_is(
            prompt,
            "write that for a non-technical reader",
            "explain that for a non-technical reader",
            "plain english version",
        )
        and top_summary
    ):
        plain = f"In simple terms: {top_summary}"
        return build_explain_response(
            query=query,
            assumption="Plain-language wording is derived from the last completed investigation turn.",
            evidence=evidence_items[:2],
            findings=summary_findings(plain),
            caveats=caveat_items[:2],
            next_actions=next_items[:1],
        )

    if prompt_is(
        prompt,
        "turn that into a checklist",
        "make that a checklist",
        "checklist version",
    ) and (top_summary or last_next_actions):
        checklist = []
        if top_summary:
            checklist.append(f"Review finding: {top_summary}")
        checklist.extend(next_items)
        return build_explain_response(
            query=query,
            assumption="Checklist is derived from the last completed investigation turn.",
            evidence=evidence_items[:2],
            findings=summary_findings(*checklist[:5]),
            caveats=caveat_items[:2],
            next_actions=checklist[:5],
        )

    if (
        prompt_is(
            prompt,
            "what is the safest next command to run?",
            "safest next command?",
            "safest next step?",
        )
        and last_next_actions
    ):
        safe_next = next((item for item in next_items if item), "")
        return build_explain_response(
            query=query,
            assumption="Safest next step is chosen from the last suggested follow-up commands.",
            evidence=evidence_items[:2],
            findings=summary_findings(f"Safest next command: {safe_next}" if safe_next else ""),
            caveats=caveat_items[:2],
            next_actions=[safe_next] if safe_next else [],
        )

    return None


# ── Artifact / export handlers ──


def handle_artifact_followup(prompt: str, memory: dict[str, Any]) -> dict[str, Any] | None:
    """Handle follow-up prompts that generate exportable artifacts from prior results."""
    query = memory["query"]
    top_summary = memory["top_summary"]
    last_evidence = memory["last_evidence"]
    last_next_actions = memory["last_next_actions"]
    evidence_items = memory["evidence_items"]
    caveat_items = memory["caveat_items"]
    next_items = memory["next_items"]

    if prompt_is(
        prompt,
        "turn this into an investigation note",
        "investigation note",
        "draft an investigation note",
    ) and (top_summary or last_evidence):
        note_lines = [
            f"Subject: Procurement probe for {query or 'current scope'}",
            f"Top finding: {top_summary}" if top_summary else "Top finding: unavailable",
        ]
        note_lines.extend(f"Evidence: {item}" for item in evidence_items[:3])
        note_lines.extend(f"Caveat: {item}" for item in caveat_items[:2])
        return build_explain_response(
            query=query,
            assumption="Investigation note is synthesized from the last completed investigation turn.",
            evidence=evidence_items[:3],
            findings=summary_findings(*note_lines),
            caveats=caveat_items[:2],
            next_actions=next_items[:3],
        )

    if prompt_is(prompt, "draft a short memo", "short memo", "write a short memo") and (top_summary or last_evidence):
        memo = [
            f"Memo: Review of procurement probe for {query or 'current scope'}.",
            f"Key point: {top_summary}" if top_summary else "Key point: unavailable.",
        ]
        if caveat_items:
            memo.append(f"Caveat: {caveat_items[0]}")
        return build_explain_response(
            query=query,
            assumption="Memo is synthesized from the last completed investigation turn.",
            evidence=evidence_items[:2],
            findings=summary_findings(*memo),
            caveats=caveat_items[:2],
            next_actions=next_items[:2],
        )

    if prompt_is(
        prompt,
        "format this as findings, evidence, caveats, next steps",
        "format as findings evidence caveats next steps",
    ) and (top_summary or last_evidence or last_next_actions):
        structured = []
        if top_summary:
            structured.append(f"Findings: {top_summary}")
        if evidence_items[:3]:
            structured.append("Evidence: " + "; ".join(evidence_items[:3]))
        if caveat_items[:2]:
            structured.append("Caveats: " + "; ".join(caveat_items[:2]))
        if next_items[:3]:
            structured.append("Next steps: " + "; ".join(next_items[:3]))
        return build_explain_response(
            query=query,
            assumption="Structured recap is synthesized from the last completed investigation turn.",
            evidence=evidence_items[:3],
            findings=summary_findings(*structured),
            caveats=caveat_items[:2],
            next_actions=next_items[:3],
        )

    if prompt_is(prompt, "turn this into json", "make this json", "export json") and (
        top_summary or last_evidence or last_next_actions
    ):
        json_blob = {
            "query": query,
            "top_finding": top_summary,
            "evidence": evidence_items[:5],
            "caveats": caveat_items[:3],
            "next_steps": next_items[:5],
        }
        return build_export_followup_response(
            query=query,
            assumption="JSON export is synthesized from the last completed investigation turn.",
            evidence=evidence_items[:5],
            findings_lines=[f"JSON: {json_blob}"],
            caveats=caveat_items[:3],
            next_actions=next_items[:5],
            export_format="json",
            export_content=json_blob,
        )

    if prompt_is(
        prompt,
        "make this a markdown report",
        "markdown report",
        "export markdown report",
    ) and (top_summary or last_evidence):
        report_evidence = evidence_items[:3]
        report_caveats = caveat_items[:2]
        report_next = next_items[:3]
        markdown_lines = [
            f"# Procurement Probe Report: {query or 'Current Scope'}",
            f"## Top Finding\n{top_summary}" if top_summary else "## Top Finding\nUnavailable",
        ]
        if report_evidence:
            markdown_lines.append("## Evidence\n- " + "\n- ".join(report_evidence))
        if report_caveats:
            markdown_lines.append("## Caveats\n- " + "\n- ".join(report_caveats))
        if report_next:
            markdown_lines.append("## Next Steps\n- " + "\n- ".join(report_next))
        markdown_content = "\n\n".join(markdown_lines)
        return build_export_followup_response(
            query=query,
            assumption="Markdown report is synthesized from the last completed investigation turn.",
            evidence=report_evidence,
            findings_lines=markdown_lines,
            caveats=report_caveats,
            next_actions=report_next,
            export_format="markdown",
            export_content=markdown_content,
        )

    if prompt_is(
        prompt,
        "export a compact case summary",
        "compact case summary",
        "case summary",
    ) and (top_summary or last_evidence):
        summary = f"Case summary: {top_summary}" if top_summary else "Case summary unavailable."
        return build_export_followup_response(
            query=query,
            assumption="Compact case summary is synthesized from the last completed investigation turn.",
            evidence=evidence_items[:2],
            findings_lines=[summary],
            caveats=caveat_items[:2],
            next_actions=next_items[:2],
            export_format="case_summary",
            export_content={
                "query": query,
                "summary": summary,
                "evidence": evidence_items[:2],
                "caveats": caveat_items[:2],
                "next_steps": next_items[:2],
            },
        )

    if prompt_is(prompt, "export a csv summary", "csv summary", "export csv summary") and (
        top_summary or last_evidence or last_next_actions
    ):
        csv_lines = [
            "section,detail",
            f'query,"{query}"',
            f'top_finding,"{top_summary}"',
        ]
        csv_lines.extend(f'evidence,"{item}"' for item in evidence_items[:3])
        csv_lines.extend(f'caveat,"{item}"' for item in caveat_items[:2])
        csv_lines.extend(f'next_step,"{item}"' for item in next_items[:3])
        csv_content = "\n".join(csv_lines)
        return build_export_followup_response(
            query=query,
            assumption="CSV summary is synthesized from the last completed investigation turn.",
            evidence=evidence_items[:3],
            findings_lines=["CSV summary prepared for export."],
            caveats=caveat_items[:2],
            next_actions=next_items[:3],
            export_format="csv",
            export_content=csv_content,
        )

    if prompt_is(prompt, "make this a case timeline", "case timeline", "export case timeline") and (
        top_summary or last_evidence or last_next_actions
    ):
        timeline_lines = [
            f"# Case Timeline: {query or 'Current Scope'}",
            f"1. Probe scope established: {query or 'unspecified'}.",
            f"2. Top finding identified: {top_summary}" if top_summary else "2. Top finding unavailable.",
        ]
        if evidence_items[:2]:
            timeline_lines.append("3. Key evidence noted: " + "; ".join(evidence_items[:2]))
        if caveat_items[:2]:
            timeline_lines.append("4. Caveats recorded: " + "; ".join(caveat_items[:2]))
        if next_items[:2]:
            timeline_lines.append("5. Next analyst steps: " + "; ".join(next_items[:2]))
        timeline_content = "\n".join(timeline_lines)
        return build_export_followup_response(
            query=query,
            assumption="Case timeline is synthesized from the last completed investigation turn.",
            evidence=evidence_items[:2],
            findings_lines=timeline_lines,
            caveats=caveat_items[:2],
            next_actions=next_items[:2],
            export_format="timeline",
            export_content=timeline_content,
        )

    if prompt_is(
        prompt,
        "turn this into a findings table",
        "findings table",
        "export findings table",
    ) and (top_summary or last_evidence or last_next_actions):
        table_lines = [
            "| Section | Details |",
            "| --- | --- |",
            f"| Scope | {query or 'unspecified'} |",
            f"| Top finding | {top_summary or 'unavailable'} |",
        ]
        if evidence_items[:2]:
            table_lines.append(f"| Evidence | {'; '.join(evidence_items[:2])} |")
        if caveat_items[:2]:
            table_lines.append(f"| Caveats | {'; '.join(caveat_items[:2])} |")
        if next_items[:2]:
            table_lines.append(f"| Next steps | {'; '.join(next_items[:2])} |")
        table_content = "\n".join(table_lines)
        return build_export_followup_response(
            query=query,
            assumption="Findings table is synthesized from the last completed investigation turn.",
            evidence=evidence_items[:2],
            findings_lines=table_lines,
            caveats=caveat_items[:2],
            next_actions=next_items[:2],
            export_format="findings_table",
            export_content=table_content,
        )

    if prompt_is(
        prompt,
        "generate a handoff note for another analyst",
        "handoff note",
        "analyst handoff",
    ) and (top_summary or last_evidence or last_next_actions):
        handoff_next = next_items[:3]
        handoff = [
            f"Handoff: current scope is {query or 'unspecified'}.",
            f"Priority finding: {top_summary}" if top_summary else "Priority finding unavailable.",
            "Recommended next steps: " + ("; ".join(handoff_next) if handoff_next else "none recorded"),
        ]
        return build_export_followup_response(
            query=query,
            assumption="Handoff note is synthesized from the last completed investigation turn.",
            evidence=evidence_items[:3],
            findings_lines=handoff,
            caveats=caveat_items[:2],
            next_actions=handoff_next,
            export_format="handoff",
            export_content={
                "scope": query or "unspecified",
                "priority_finding": top_summary,
                "evidence": evidence_items[:3],
                "caveats": caveat_items[:2],
                "next_steps": handoff_next,
            },
        )

    return None


# ── Export audit handlers ──


def handle_export_audit_followup(prompt: str, memory: dict[str, Any]) -> dict[str, Any] | None:
    """Handle follow-up prompts that audit prior export artifacts."""
    query = memory["query"]
    last_export_format = memory["last_export_format"]
    last_export_path = memory["last_export_path"]
    last_export_destination = memory["last_export_destination"]
    recent_exports = memory["recent_exports"]
    last_export_artifact = memory["last_export_artifact"]

    if prompt_is(
        prompt,
        "show last export destination",
        "last export destination",
        "where did the last export go?",
    ) and (last_export_destination or last_export_path):
        destination = last_export_path or last_export_destination
        return build_audit_followup_response(
            query=query,
            assumption="Export destination is replayed from the persisted session artifact log.",
            findings_lines=[f"Last export destination: {destination}"],
        )

    if (
        prompt_is(
            prompt,
            "what was the last export format?",
            "last export format",
            "show last export format",
        )
        and last_export_format
    ):
        return build_audit_followup_response(
            query=query,
            assumption="Export format is replayed from the persisted session artifact log.",
            findings_lines=[f"Last export format: {last_export_format}"],
        )

    if (
        prompt_is(
            prompt,
            "list prior exports",
            "show prior exports",
            "what exports have i made?",
        )
        and recent_exports
    ):
        return build_audit_followup_response(
            query=query,
            assumption="Prior exports are replayed from the persisted session artifact log.",
            findings_lines=[f"Prior export: {item}" for item in recent_exports],
        )

    selected_artifact = resolve_export_artifact_for_prompt(prompt, last_export_artifact)
    if isinstance(selected_artifact, dict):
        export_format = str(selected_artifact.get("export_format", "")).strip()
        export_content = selected_artifact.get("export_content")
        if export_format and export_content is not None:
            destination = last_export_path or last_export_destination or "stdout"
            return build_audit_followup_response(
                query=query,
                assumption="Export content is replayed from the persisted session artifact log.",
                findings_lines=[
                    f"Re-export prepared from the last {export_format} artifact.",
                    f"Previous destination: {destination}",
                ],
                export={"format": export_format, "content": export_content},
            )

    return None


# ── Handler chain ──

FOLLOWUP_HANDLERS = [
    handle_explanation_followup,
    handle_style_followup,
    handle_artifact_followup,
    handle_export_audit_followup,
]


def dispatch_followup(
    prompt: str,
    memory: dict[str, Any],
    handlers: list[Any] | None = None,
) -> dict[str, Any] | None:
    """Dispatch a normalized prompt through the handler chain.

    Returns the first non-None response, or None if no handler matched.
    """
    effective_handlers = handlers if handlers is not None else FOLLOWUP_HANDLERS
    for handler in effective_handlers:
        response = handler(prompt, memory)
        if response is not None:
            return response
    return None
