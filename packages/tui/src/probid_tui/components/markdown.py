"""Minimal markdown-to-text renderer component."""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass

from probid_tui.components.text import Text


def _identity(s: str) -> str:
    return s


@dataclass(frozen=True)
class DefaultTextStyle:
    color: Callable[[str], str] | None = None
    bg_color: Callable[[str], str] | None = None
    bold: bool = False
    italic: bool = False
    strikethrough: bool = False
    underline: bool = False


@dataclass(frozen=True)
class MarkdownTheme:
    heading: Callable[[str], str] = _identity
    link: Callable[[str], str] = _identity
    link_url: Callable[[str], str] = _identity
    code: Callable[[str], str] = _identity
    code_block: Callable[[str], str] = _identity
    code_block_border: Callable[[str], str] = _identity
    quote: Callable[[str], str] = _identity
    quote_border: Callable[[str], str] = _identity
    hr: Callable[[str], str] = _identity
    list_bullet: Callable[[str], str] = _identity
    bold: Callable[[str], str] = _identity
    italic: Callable[[str], str] = _identity
    strikethrough: Callable[[str], str] = _identity
    underline: Callable[[str], str] = _identity


class Markdown(Text):
    def __init__(
        self,
        text: str = "",
        padding_x: int = 1,
        padding_y: int = 1,
        theme: MarkdownTheme | None = None,
        default_style: DefaultTextStyle | None = None,
    ):
        super().__init__("", padding_x=padding_x, padding_y=padding_y)
        self._source = text
        self.theme = theme or MarkdownTheme()
        self.default_style = default_style or DefaultTextStyle()
        self.set_text(text)

    def set_text(self, text: str) -> None:
        self._source = text
        rendered = self._render_markdown(text)
        super().set_text(rendered)

    def _render_markdown(self, source: str) -> str:
        out: list[str] = []
        for line in source.splitlines():
            if line.startswith("#"):
                out.append(self.theme.heading(line.lstrip("# ").strip()))
            elif line.startswith(">"):
                out.append(self.theme.quote(line))
            elif line.startswith(("-", "*", "+")):
                out.append(self.theme.list_bullet("•") + " " + line[1:].strip())
            elif line.startswith("```"):
                out.append(self.theme.code_block_border(line))
            else:
                out.append(line)
        return "\n".join(out)
