"""Check the documented station components against the runtime and graphics index."""

import json
import re
import unittest

from graphics import GRAPHICS, LIBRARY

ROOT = LIBRARY.parents[2]
DESIGN = ROOT / "docs/design"


class ComponentCatalogTests(unittest.TestCase):
    longMessage = False

    def test_each_registered_kind_has_one_specification(self):
        registry = (LIBRARY / "registry.ts").read_text(encoding="utf-8")
        definitions = re.search(r"export const components:[^=]+=\s*\[(.*?)\]\s*as const", registry, re.S)
        self.assertIsNotNone(definitions, "Check the component registry declaration")
        kinds = [name.strip() for name in definitions[1].split(",") if name.strip()]
        self.assertCountEqual(kinds, GRAPHICS.keys())
        catalog = DESIGN / "components.md"
        self.assertTrue(catalog.is_file(), "Missing component specifications")
        sections = re.split(r"^### (\w+)\s*$", catalog.read_text(encoding="utf-8"), flags=re.M)
        self.assertCountEqual(sections[1::2], kinds)
        for kind, section in zip(sections[1::2], sections[2::2]):
            with self.subTest(component=kind):
                for field in ("Behavior", "States", "Acceptance"):
                    self.assertRegex(section, rf"(?m)^\*\*{field}\*\* \S.+")

    def test_station_templates_match_view_slots(self):
        project = ROOT / "examples/projects/cell1-station/views/machine.json"
        layout = json.loads(project.read_text(encoding="utf-8"))["root"]
        offset = 2 if layout["props"]["customHeader"] else 1
        slots = layout["children"][offset:]
        pages = layout["props"]["pages"]
        self.assertEqual(len(pages), len(slots))
        templates = DESIGN / "templates.md"
        self.assertTrue(templates.is_file(), "Missing station templates")
        text = templates.read_text(encoding="utf-8")
        for page, slot in zip(pages, slots):
            with self.subTest(page=page):
                self.assertIn(f"### {page} · `{slot['id']}`", text, f"Check template for {page}")

    def test_station_authoring_links(self):
        for page in ("README.md", "AGENTS.md"):
            text = (DESIGN / page).read_text(encoding="utf-8")
            for reference in ("components.md", "templates.md"):
                with self.subTest(page=page, reference=reference):
                    self.assertIn(f"]({reference})", text, f"Link {reference} from {page}")
                    self.assertTrue((DESIGN / reference).is_file())


if __name__ == "__main__":
    unittest.main()
