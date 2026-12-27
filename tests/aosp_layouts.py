#!/usr/bin/env python3
"""Unit and contract tests for AOSP LatinIME XML layout & moreKeys resolution."""
from __future__ import annotations

import hashlib
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
DATA = ROOT / "data/layouts/aosp"


def load_builder():
    spec = importlib.util.spec_from_file_location(
        "build_aosp_layouts", ROOT / "scripts/build-aosp-layouts.py"
    )
    mod = importlib.util.module_from_spec(spec)
    assert spec and spec.loader
    spec.loader.exec_module(mod)
    return mod


class AospLayoutsTest(unittest.TestCase):
    def test_xml_merge_include_morekeys_and_cycle_guard(self):
        mod = load_builder()
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            xml_dir = root / "xml"
            res_dir = root / "res"
            xml_dir.mkdir()
            (res_dir / "values").mkdir(parents=True)
            (res_dir / "values-fr").mkdir(parents=True)

            (res_dir / "values/donottranslate-more-keys.xml").write_text(
                '<resources><string name="keyspec_q">q</string>'
                '<string name="morekeys_e">è,é</string></resources>',
                encoding="utf-8",
            )
            (res_dir / "values-fr/donottranslate-more-keys.xml").write_text(
                '<resources><string name="morekeys_e">é,è,ê,%,ë</string></resources>',
                encoding="utf-8",
            )

            ns = 'xmlns:latin="http://schemas.android.com/apk/res/com.android.inputmethod.latin"'
            (xml_dir / "keyboard_layout_set_demo.xml").write_text(
                f'<KeyboardLayoutSet {ns}><Element latin:elementName="alphabet" '
                'latin:elementKeyboard="@xml/kbd_demo"/></KeyboardLayoutSet>',
                encoding="utf-8",
            )
            (xml_dir / "kbd_demo.xml").write_text(
                f'<Keyboard {ns}><include latin:keyboardLayout="@xml/rows_demo"/></Keyboard>',
                encoding="utf-8",
            )
            (xml_dir / "rows_demo.xml").write_text(
                f'<merge {ns}><Row><include latin:keyboardLayout="@xml/rowkeys_demo1"/></Row></merge>',
                encoding="utf-8",
            )
            (xml_dir / "rowkeys_demo1.xml").write_text(
                f'<merge {ns}><Key latin:keySpec="!text/keyspec_q"/>'
                '<Key latin:keySpec="e" latin:moreKeys="!text/morekeys_e"/></merge>',
                encoding="utf-8",
            )

            resolved = mod.resolve_layout_set(xml_dir, res_dir, "demo", "fr")
            self.assertEqual(resolved["rows"], [["q", "e"]])
            self.assertEqual(resolved["more_keys"]["e"], ["é", "è", "ê", "ë"])

            # Cycle detection
            (xml_dir / "loop_a.xml").write_text(
                f'<merge {ns}><include latin:keyboardLayout="@xml/loop_b"/></merge>',
                encoding="utf-8",
            )
            (xml_dir / "loop_b.xml").write_text(
                f'<merge {ns}><include latin:keyboardLayout="@xml/loop_a"/></merge>',
                encoding="utf-8",
            )
            with self.assertRaises(ValueError):
                mod.resolve_xml_keys(xml_dir, "loop_a", {})

    def test_generated_aosp_layouts_contract(self):
        self.assertTrue((DATA / "layouts.json").is_file())
        self.assertTrue((DATA / "SOURCES.json").is_file())
        meta = json.loads((DATA / "SOURCES.json").read_text(encoding="utf-8"))
        self.assertEqual(meta["license"], "Apache-2.0")
        self.assertEqual(len(meta["commit"]), 40)
        self.assertEqual(
            hashlib.sha256((DATA / "layouts.json").read_bytes()).hexdigest(),
            meta["layouts_sha256"],
        )
        layouts = json.loads((DATA / "layouts.json").read_text(encoding="utf-8"))
        self.assertEqual(len(layouts), meta["locales"])
        self.assertGreaterEqual(len(layouts), 35)
        # Spot-check real AOSP rows and accents
        self.assertEqual(layouts["fr"]["rows"][0][:2], ["a", "z"])
        self.assertIn("é", layouts["fr"]["more_keys"]["e"])
        self.assertEqual(layouts["de"]["rows"][0][5], "z")
        self.assertIn("ß", layouts["de"]["more_keys"]["s"])
        self.assertIn("ñ", layouts["es"]["rows"][1])
        self.assertIn("ğ", layouts["tr"]["more_keys"]["g"])
        self.assertIn("ё", layouts["ru"]["more_keys"]["е"])


if __name__ == "__main__":
    unittest.main()
