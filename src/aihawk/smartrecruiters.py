"""SmartRecruiters OneClick UI adapter for nested open shadow DOMs.

Uses strictly read-only, assignment-free JavaScript for browser_evaluate to inspect
OC-ONECLICK-FORM-ROOT / OC-ONECLICK-FORM / OC-EASY-APPLY / SPL-FORM-FIELD shadow roots,
locate Experience and Education 'Add' buttons via their section headings, verify viewport
coordinates, and confirm DOM changes after trusted browser_click_at actions."""

from __future__ import annotations

import json
from typing import Any

# Strictly read-only and assignment-free (no '=' assignments, no .click(), no .scrollIntoView())
# so invisible_playwright_mcp's browser_evaluate accepts it every time.
FIND_SECTION_ADD_BUTTON_JS = """((sectionName) => {
  const collect = (root, acc) => {
    Array.from(root.querySelectorAll('*')).forEach((el) => {
      acc.push(el);
      if (el.shadowRoot) collect(el.shadowRoot, acc);
    });
    return acc;
  };
  const all = collect(document, []);
  const target = sectionName.toLowerCase();
  const headings = all.filter((el) => {
    const tag = (el.tagName || '').toLowerCase();
    const role = (el.getAttribute && el.getAttribute('role')) || '';
    const txt = (el.textContent || '').trim().toLowerCase();
    return (tag.startsWith('h') || role === 'heading' || tag.includes('typography-title')) && txt === target;
  });
  const candidates = [];
  headings.forEach((heading) => {
    const hRect = heading.getBoundingClientRect();
    const btns = all.filter((el) => {
      const tag = (el.tagName || '').toLowerCase();
      const role = (el.getAttribute && el.getAttribute('role')) || '';
      const txt = (el.textContent || '').trim().toLowerCase();
      const aria = ((el.getAttribute && el.getAttribute('aria-label')) || '').toLowerCase();
      if (!(tag === 'button' || role === 'button')) return false;
      if (!(txt === 'add' || txt.startsWith('add ') || aria.includes('add ' + target))) return false;
      const r = el.getBoundingClientRect();
      return r.width > 0 && r.height > 0 && r.top >= hRect.top - 40 && r.top <= hRect.bottom + 260;
    });
    btns.forEach((btn) => {
      const r = btn.getBoundingClientRect();
      candidates.push({
        section: sectionName,
        text: (btn.textContent || '').trim(),
        x: Math.round(r.left + r.width / 2),
        y: Math.round(r.top + r.height / 2),
        inViewport: r.top >= 0 && r.left >= 0 && r.bottom <= window.innerHeight && r.right <= window.innerWidth,
        viewport: { width: window.innerWidth, height: window.innerHeight },
        distance: Math.abs(r.top - hRect.top)
      });
    });
  });
  candidates.sort((a, b) => a.distance - b.distance);
  return candidates[0] || null;
})"""

COUNT_SECTION_ENTRIES_JS = """((sectionName) => {
  const collect = (root, acc) => {
    Array.from(root.querySelectorAll('*')).forEach((el) => {
      acc.push(el);
      if (el.shadowRoot) collect(el.shadowRoot, acc);
    });
    return acc;
  };
  const all = collect(document, []);
  const target = sectionName.toLowerCase();
  const headings = all.filter((el) => {
    const txt = (el.textContent || '').trim().toLowerCase();
    return txt === target;
  });
  const inputs = all.filter((el) => {
    const tag = (el.tagName || '').toLowerCase();
    return tag === 'input' || tag === 'textarea' || tag === 'select';
  });
  return { headings: headings.length, inputs: inputs.length };
})"""


def build_find_add_js(section_name: str) -> str:
    return f"{FIND_SECTION_ADD_BUTTON_JS}({json.dumps(section_name)})"


def build_count_entries_js(section_name: str) -> str:
    return f"{COUNT_SECTION_ENTRIES_JS}({json.dumps(section_name)})"


def is_valid_viewport_point(info: dict[str, Any] | None) -> bool:
    """Verify returned coordinates are inside the active viewport."""
    if not isinstance(info, dict):
        return False
    x, y = info.get("x"), info.get("y")
    vp = info.get("viewport") or {}
    w, h = vp.get("width", 0), vp.get("height", 0)
    if not isinstance(x, (int, float)) or not isinstance(y, (int, float)):
        return False
    return 0 <= x <= w and 0 <= y <= h and bool(info.get("inViewport", False))


async def click_section_add(session: Any, section_name: str) -> tuple[bool, str]:
    """Deterministically locate and click the 'Add' button under `section_name` (e.g. 'Experience' or 'Education')
    and verify that the form's input count increased."""
    before_raw = await session.call_tool("browser_evaluate", {"expression": build_count_entries_js(section_name)})
    before_text = "\n".join(getattr(p, "text", "") for p in getattr(before_raw, "content", []) if getattr(p, "text", ""))
    try:
        before = json.loads(before_text) if not getattr(before_raw, "isError", False) else {}
    except ValueError:
        before = {}

    found_raw = await session.call_tool("browser_evaluate", {"expression": build_find_add_js(section_name)})
    found_text = "\n".join(getattr(p, "text", "") for p in getattr(found_raw, "content", []) if getattr(p, "text", ""))
    try:
        info = json.loads(found_text) if not getattr(found_raw, "isError", False) else None
    except ValueError:
        info = None

    if not isinstance(info, dict):
        return False, f"No '{section_name}' Add button found in open shadow DOM."

    if not is_valid_viewport_point(info):
        return False, f"'{section_name}' Add button at ({info.get('x')}, {info.get('y')}) is outside viewport; scroll first."

    await session.call_tool("browser_click_at", {"x": info["x"], "y": info["y"]})

    after_raw = await session.call_tool("browser_evaluate", {"expression": build_count_entries_js(section_name)})
    after_text = "\n".join(getattr(p, "text", "") for p in getattr(after_raw, "content", []) if getattr(p, "text", ""))
    try:
        after = json.loads(after_text) if not getattr(after_raw, "isError", False) else {}
    except ValueError:
        after = {}

    if int(after.get("inputs", 0)) > int(before.get("inputs", 0)):
        return True, f"Opened '{section_name}' form entry at ({info['x']}, {info['y']})."
    return False, f"Clicked '{section_name}' Add button at ({info['x']}, {info['y']}), but form did not expand."
