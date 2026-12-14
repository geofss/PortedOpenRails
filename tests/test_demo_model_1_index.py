#!/usr/bin/env python3
"""Regression tests for the CI-built bundled route index."""
import importlib.util
import json
import os
import tempfile
import unittest
import zipfile

SCRIPT = os.path.join(os.path.dirname(__file__), "..", "tools", "build_demo_model_1_index.py")
spec = importlib.util.spec_from_file_location("demo_index_builder", SCRIPT)
builder = importlib.util.module_from_spec(spec)
spec.loader.exec_module(builder)

class DemoRouteIndexTests(unittest.TestCase):
    def test_index_fields_and_offsets_match_zip(self):
        with tempfile.TemporaryDirectory() as directory:
            archive_path = os.path.join(directory, "route.zip")
            index_path = os.path.join(directory, "index.json")
            with zipfile.ZipFile(archive_path, "w", zipfile.ZIP_DEFLATED) as archive:
                archive.writestr("Route/Example.trk", b"track data")
                archive.writestr("World/00000000.w", b"world data")
            builder.main(archive_path, index_path)
            index = json.load(open(index_path, encoding="utf-8"))
            self.assertEqual(index["version"], 1)
            import hashlib
            with open(archive_path, "rb") as archive_file:
                self.assertEqual(index["archiveSha256"], hashlib.sha256(archive_file.read()).hexdigest())
            self.assertEqual(len(index["entries"]), 2)
            with zipfile.ZipFile(archive_path) as archive:
                by_name = {item.filename: item for item in archive.infolist()}
                for entry in index["entries"]:
                    info = by_name[entry["path"]]
                    self.assertEqual(entry["uncompressedSize"], info.file_size)
                    self.assertEqual(entry["compressedSize"], info.compress_size)
                    self.assertEqual(entry["crc32"], info.CRC)
                    self.assertEqual(entry["compressionMethod"], info.compress_type)
                    self.assertEqual(archive.read(entry["path"]), b"track data" if entry["path"].endswith(".trk") else b"world data")

    def test_rejects_unsafe_paths(self):
        with tempfile.TemporaryDirectory() as directory:
            archive_path = os.path.join(directory, "bad.zip")
            index_path = os.path.join(directory, "index.json")
            with zipfile.ZipFile(archive_path, "w") as archive:
                archive.writestr("../escape.txt", "bad")
            with self.assertRaises(ValueError):
                builder.main(archive_path, index_path)

if __name__ == "__main__":
    unittest.main()
