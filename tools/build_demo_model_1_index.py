#!/usr/bin/env python3
"""Build the trusted Demo Model 1 ZIP entry index for browser preinstallation."""
import hashlib
import json
import sys
import zipfile

def main(zip_path, output_path):
    entries = []
    seen = set()
    with zipfile.ZipFile(zip_path) as archive:
        for item in archive.infolist():
            if item.is_dir():
                continue
            path = item.filename.replace("\\", "/")
            parts = path.split("/")
            if not path or path.startswith("/") or any(p in ("", ".", "..") for p in parts):
                raise ValueError(f"unsafe ZIP entry path: {path!r}")
            if ":" in path or "\0" in path:
                raise ValueError(f"unsafe ZIP entry path: {path!r}")
            key = path.casefold()
            if key in seen:
                raise ValueError(f"duplicate entry path: {path}")
            seen.add(key)
            with archive.open(item) as source:
                # Opening reads the entry fully, validating the ZIP CRC.
                while source.read(1024 * 1024):
                    pass
            with open(zip_path, "rb") as raw:
                raw.seek(item.header_offset)
                header = raw.read(30)
            if len(header) != 30 or header[:4] != b"PK\x03\x04":
                raise ValueError(f"invalid local header: {path}")
            name_len = int.from_bytes(header[26:28], "little")
            extra_len = int.from_bytes(header[28:30], "little")
            data_offset = item.header_offset + 30 + name_len + extra_len
            if data_offset + item.compress_size > archive.start_dir:
                raise ValueError(f"entry data overlaps central directory: {path}")
            entries.append({
                "path": path, "uncompressedSize": item.file_size,
                "compressedSize": item.compress_size, "compressionMethod": item.compress_type,
                "crc32": item.CRC, "dataOffset": data_offset
            })
    entries.sort(key=lambda e: e["path"])
    digest = hashlib.sha256()
    with open(zip_path, "rb") as archive_file:
        for chunk in iter(lambda: archive_file.read(1024 * 1024), b""):
            digest.update(chunk)
    out = {"version": 1, "archiveSha256": digest.hexdigest(), "entries": entries}
    with open(output_path, "w", encoding="utf-8") as target:
        json.dump(out, target, separators=(",", ":"))
    print(f"Generated index: {len(entries)} files; {sum(e['uncompressedSize'] for e in entries)} bytes uncompressed")

if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
