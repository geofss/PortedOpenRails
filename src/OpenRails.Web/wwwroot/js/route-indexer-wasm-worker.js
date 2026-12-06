import init, { parse_central_directory } from "../wasm/route-indexer/route_indexer.js";

let initialized;
self.onmessage = async event => {
    try {
        initialized ??= init();
        await initialized;
        const { centralBuffer, archiveSize, centralOffset, entryCount } = event.data ?? {};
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
        self.postMessage({ ok: true, index });
    } catch (error) {
        self.postMessage({ ok: false, error: error?.message ?? String(error) });
    }
};
