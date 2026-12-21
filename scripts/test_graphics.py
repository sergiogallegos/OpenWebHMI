"""Offline catalog and theme export behavior."""

import json
import struct
import tempfile
import unittest
from pathlib import Path

import graphics


class GraphicsTests(unittest.TestCase):
    def test_full_hd_gallery(self):
        captures = Path(__file__).resolve().parents[1] / "apps/website/public/screenshots"
        for theme in graphics.PALETTES:
            modes = ["dark" if theme == "Tide" else "light"]
            if theme == "Process":
                modes = ["light", "light-fault", "dark", "dark-fault"]
            for mode in modes:
                path = captures / f"palette-{theme.lower()}-{mode}.png"
                with self.subTest(image=path.name), path.open("rb") as image:
                    header = image.read(24)
                    self.assertEqual(header[:8], b"\x89PNG\r\n\x1a\n")
                    self.assertEqual(struct.unpack(">II", header[16:24]), (1920, 1080))

    def test_find_by_purpose(self):
        results = graphics.search("PERMISSIVE")
        self.assertEqual(results["MachineCommand"]["access"], "command")
        self.assertEqual(results["PermissiveList"]["access"], "display")
        self.assertNotIn("Button", results)

    def test_export_never_replaces_local_edits(self):
        with tempfile.TemporaryDirectory() as directory:
            destination = Path(directory) / "theme" / "theme.json"
            graphics.export_theme("Fern", "dark", destination)
            theme = json.loads(destination.read_text())
            self.assertEqual(theme["mode"], "dark")
            self.assertEqual(theme["dark"]["accent"], "#70dbac")
            with self.assertRaises(FileExistsError):
                graphics.export_theme("Sun", None, destination)
            self.assertEqual(json.loads(destination.read_text()), theme)
            self.assertEqual(graphics.PALETTES["Fern"]["mode"], "light")
