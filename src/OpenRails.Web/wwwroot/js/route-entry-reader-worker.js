const archives = new Map();
const crcTable = (() => {
    const table = new Uint32Array(256);
    for (let n = 0; n < 256; n++) {
        let value = n;
        for (let bit = 0; bit < 8; bit++)
            value = (value & 1) ? (0xedb88320 ^ (value >>> 1)) : (value >>> 1);
        table[n] = value >>> 0;
    }
    return table;
})();

async function readEntry(archiveFile, entry, maximumEntryBytes) {
    if (!entry || typeof entry.path !== "string" ||
        !Number.isSafeInteger(entry.uncompressedSize) || entry.uncompressedSize < 0 ||
        entry.uncompressedSize > maximumEntryBytes ||
        !Number.isSafeInteger(entry.compressedSize) || entry.compressedSize < 0 ||
        !Number.isSafeInteger(entry.dataOffset) || entry.dataOffset < 30 ||
        !Number.isInteger(entry.crc32) || entry.crc32 < 0 || entry.crc32 > 0xffffffff ||
        (entry.compressionMethod !== 0 && entry.compressionMethod !== 8) ||
        entry.dataOffset + entry.compressedSize > archiveFile.size) {
        throw new Error("Invalid or out-of-bounds route entry descriptor.");
    }

    let stream = archiveFile.slice(
        entry.dataOffset, entry.dataOffset + entry.compressedSize
    ).stream();
    if (entry.compressionMethod === 8) {
        if (typeof DecompressionStream === "undefined")
            throw new Error("This browser does not support background ZIP decompression.");
        stream = stream.pipeThrough(new DecompressionStream("deflate-raw"));
    }

    let crc = 0xffffffff;
    let total = 0;
    const verifier = new TransformStream({
        transform(chunk, controller) {
            const bytes = chunk instanceof Uint8Array ? chunk : new Uint8Array(chunk);
            total += bytes.byteLength;
            if (!Number.isSafeInteger(total) || total > entry.uncompressedSize)
                throw new Error("ZIP entry expanded beyond its declared size: " + entry.path);
            for (let i = 0; i < bytes.length; i++)
                crc = crcTable[(crc ^ bytes[i]) & 0xff] ^ (crc >>> 8);
            controller.enqueue(bytes);
        },
        flush() {
            if (total !== entry.uncompressedSize || ((crc ^ 0xffffffff) >>> 0) !== entry.crc32)
                throw new Error("ZIP entry size or CRC-32 validation failed: " + entry.path);
        }
    });
    const blob = await new Response(stream.pipeThrough(verifier)).blob();
    if (blob.size !== entry.uncompressedSize)
        throw new Error("ZIP entry materialization size mismatch: " + entry.path);
    return new Uint8Array(await blob.arrayBuffer());
}

self.onmessage = async event => {
    const message = event.data;
    if (message?.type === "register") {
        if (typeof message.key !== "string" || !(message.archiveFile instanceof Blob)) {
            self.postMessage({ type: "registered", key: message?.key, ok: false, error: "Invalid archive worker registration." });
            return;
        }
        archives.set(message.key, message.archiveFile);
        self.postMessage({ type: "registered", key: message.key, ok: true });
        return;
    }
    if (message?.type !== "read-batch") return;

    try {
        const archiveFile = archives.get(message.key);
        if (!archiveFile) throw new Error("The route archive is not registered in the background reader.");
        if (!Array.isArray(message.entries) || message.entries.length === 0 || message.entries.length > 32)
            throw new Error("Invalid background route-entry batch.");
        const maximumEntryBytes = message.maximumEntryBytes;
        const maximumBatchBytes = message.maximumBatchBytes;
        if (!Number.isSafeInteger(maximumEntryBytes) || maximumEntryBytes <= 0 ||
            !Number.isSafeInteger(maximumBatchBytes) || maximumBatchBytes <= 0)
            throw new Error("Invalid background route-entry limits.");

        const buffers = [];
        let totalLength = message.entries.length * 4;
        for (const entry of message.entries) {
            const bytes = await readEntry(archiveFile, entry, maximumEntryBytes);
            totalLength += bytes.byteLength;
            if (!Number.isSafeInteger(totalLength) ||
                totalLength > maximumBatchBytes + maximumEntryBytes + message.entries.length * 4)
                throw new Error("Background route-entry batch exceeded its transfer bound.");
            buffers.push(bytes);
        }

        const packed = new Uint8Array(totalLength);
        const view = new DataView(packed.buffer);
        let offset = 0;
        for (const bytes of buffers) {
            view.setUint32(offset, bytes.byteLength, true);
            offset += 4;
            packed.set(bytes, offset);
            offset += bytes.byteLength;
        }
        self.postMessage({ type: "read-batch-result", requestId: message.requestId, buffer: packed.buffer }, [packed.buffer]);
    } catch (error) {
        self.postMessage({
            type: "read-batch-result",
            requestId: message?.requestId,
            error: error?.message ?? String(error)
        });
    }
};
