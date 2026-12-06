import init, { parse_central_directory } from "../wasm/route-indexer/route_indexer.js?v=rust-wasm-index-v1";

let initialized;
self.onmessage = async event => {
    try {
        initialized ??= init();
        await initialized;
        const { centralBuffer, archiveFile, archiveSize, centralOffset, entryCount } = event.data ?? {};
        if (!(centralBuffer instanceof ArrayBuffer)) throw new Error("Central-directory buffer is missing.");
        const centralBytes = new Uint8Array(centralBuffer);
        const parsed = parse_central_directory(centralBytes, BigInt(archiveSize), BigInt(centralOffset), entryCount);
        const index = {
            entryCount: Number(parsed.entryCount),
            totalUncompressedBytes: Number(parsed.totalUncompressedBytes),
            entries: parsed.entries.map(entry => ({
                path: entry.path,
                uncompressedSize: Number(entry.uncompressedSize),
                compressedSize: Number(entry.compressedSize),
                compressionMethod: Number(entry.compressionMethod),
                flags: Number(entry.flags),
                crc32: Number(entry.crc32),
                localOffset: Number(entry.localOffset)
            }))
        };
        if (!Number.isSafeInteger(index.totalUncompressedBytes) ||
            index.entries.some(entry => !Number.isSafeInteger(entry.localOffset) ||
                !Number.isSafeInteger(entry.uncompressedSize) || !Number.isSafeInteger(entry.compressedSize))) {
            throw new Error("Rust index contains values outside JavaScript's safe integer range.");
        }
        if (!(archiveFile instanceof Blob) || archiveFile.size !== archiveSize) {
            throw new Error("The worker did not receive the expected immutable route archive snapshot.");
        }
        const ranges = [];
        for (let i = 0; i < index.entries.length; i++) {
            const entry = index.entries[i];
            const headerBytes = new Uint8Array(await archiveFile.slice(entry.localOffset, entry.localOffset + 30).arrayBuffer());
            if (headerBytes.byteLength !== 30) throw new Error("Truncated local ZIP header: " + entry.path);
            const header = new DataView(headerBytes.buffer, headerBytes.byteOffset, headerBytes.byteLength);
            if (header.getUint32(0, true) !== 0x04034b50) throw new Error("Invalid local ZIP header: " + entry.path);
            const flags = header.getUint16(6, true);
            const method = header.getUint16(8, true);
            if (flags !== entry.flags || (flags & 1) !== 0 || (method !== 0 && method !== 8) || method !== entry.compressionMethod) {
                throw new Error("Inconsistent local ZIP flags or compression method: " + entry.path);
            }
            const nameLength = header.getUint16(26, true);
            const extraLength = header.getUint16(28, true);
            const nameBytes = new Uint8Array(await archiveFile.slice(
                entry.localOffset + 30, entry.localOffset + 30 + nameLength).arrayBuffer());
            if (nameBytes.byteLength !== nameLength) throw new Error("Truncated local ZIP filename: " + entry.path);
            const localName = new TextDecoder((flags & 0x800) !== 0 ? "utf-8" : "windows-1252", { fatal: true }).decode(nameBytes);
            const replacedName = localName.replace(/\\/g, "/");
            const normalized = replacedName.split("/").filter(Boolean);
            if (!replacedName || replacedName.startsWith("/") || /^[a-zA-Z]:/.test(replacedName) ||
                replacedName.includes("\\0") || !normalized.length ||
                normalized.some(part => part === "." || part === ".." || part.includes(":")) ||
                normalized.join("/") !== entry.path) {
                throw new Error("Local and central ZIP filenames do not match: " + entry.path);
            }
            entry.dataOffset = entry.localOffset + 30 + nameLength + extraLength;
            const dataEnd = entry.dataOffset + entry.compressedSize;
            if (!Number.isSafeInteger(entry.dataOffset) || !Number.isSafeInteger(dataEnd) ||
                entry.dataOffset > centralOffset || dataEnd > centralOffset) {
                throw new Error("ZIP entry data overlaps or extends beyond central directory: " + entry.path);
            }
            ranges.push({ start: entry.localOffset, end: dataEnd, path: entry.path });
        }
        ranges.sort((a, b) => a.start - b.start);
        for (let i = 1; i < ranges.length; i++) {
            if (ranges[i].start < ranges[i - 1].end) {
                throw new Error("ZIP local records overlap: " + ranges[i - 1].path + " and " + ranges[i].path);
            }
        }
        self.postMessage({ ok: true, index });
    } catch (error) {
        self.postMessage({ ok: false, error: error?.message ?? String(error) });
    }
};
