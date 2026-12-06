const DIRECTORY_NAME = "portedopenrails-packages";
function profileDirectoryName(profileId) {
    if (typeof profileId !== "string" || !(profileId === "default" || /^[0-9a-f]{32}$/i.test(profileId)))
        throw new Error("Invalid installation profile identifier.");
    return profileId;
}
async function getProfileDirectory(root, profileId, create = false) {
    const packages = await root.getDirectoryHandle(DIRECTORY_NAME, { create });
    if (typeof packages.getDirectoryHandle !== "function") return packages;
    const profiles = await packages.getDirectoryHandle("profiles", { create });
    if (typeof profiles.getDirectoryHandle !== "function") return profiles;
    return profiles.getDirectoryHandle(profileDirectoryName(profileId), { create });
}

async function resolveArchiveDirectory(root, id, profileId) {
    let profileDirectory = null;
    try { profileDirectory = await getProfileDirectory(root, profileId); }
    catch (error) { if (error?.name !== "NotFoundError") throw error; }
    if (profileDirectory) {
        try { await profileDirectory.getFileHandle(id + ".json"); return profileDirectory; }
        catch (error) { if (error?.name !== "NotFoundError") throw error; }
    }
    // Legacy Default archives were stored directly in the package directory.
    if (profileId === "default") {
        const legacy = await root.getDirectoryHandle(DIRECTORY_NAME);
        await legacy.getFileHandle(id + ".json");
        return legacy;
    }
    throw new DOMException("Stored archive metadata was not found in this profile.", "NotFoundError");
}

const MAX_ENTRIES = 100_000;
const MAX_CENTRAL_DIRECTORY_BYTES = 256 * 1024 * 1024;
const EOCD_SIGNATURE = 0x06054b50;
const ZIP64_EOCD_SIGNATURE = 0x06064b50;
const ZIP64_LOCATOR_SIGNATURE = 0x07064b50;
const CENTRAL_SIGNATURE = 0x02014b50;
const LOCAL_SIGNATURE = 0x04034b50;
const UINT16_MAX = 0xffff;
const UINT32_MAX = 0xffffffff;

// A route import opens thousands of entries. Cache the validated directory index,
// lookup map, metadata, and immutable OPFS File so each entry is O(1) to locate.
const archiveContextCache = new Map();
const MAX_CACHED_ARCHIVE_CONTEXTS = 2;
let entryReaderWorker = null;
let entryReaderRequestId = 0;
const entryReaderPending = new Map();
const entryReaderRegisteredArchives = new Set();

function getEntryReaderWorker() {
    if (entryReaderWorker) return entryReaderWorker;
    const worker = new Worker(new URL("./route-entry-reader-worker.js?v=background-entry-reader-v1", import.meta.url), { type: "module" });
    worker.onmessage = event => {
        const message = event.data;
        if (message?.type === "read-batch-result") {
            const pending = entryReaderPending.get(message.requestId);
            if (!pending) return;
            entryReaderPending.delete(message.requestId);
            if (message.error) pending.reject(new Error(message.error));
            else pending.resolve(new Uint8Array(message.buffer));
        }
    };
    worker.onerror = event => {
        const error = new Error("Background route-entry worker failed: " + (event.message || "unknown worker error"));
        for (const pending of entryReaderPending.values()) pending.reject(error);
        entryReaderPending.clear();
        entryReaderRegisteredArchives.clear();
        worker.terminate();
        if (entryReaderWorker === worker) entryReaderWorker = null;
    };
    entryReaderWorker = worker;
    return worker;
}
const INDEX_YIELD_INTERVAL = 128;
function yieldToBrowser() { return new Promise(resolve => setTimeout(resolve, 0)); }

function validateId(id) {
    if (typeof id !== "string" || !/^[0-9a-f-]{36}$/i.test(id)) {
        throw new Error("Invalid staged archive identifier.");
    }
    return id;
}

function readU64(view, offset) {
    const value = view.getBigUint64(offset, true);
    if (value > BigInt(Number.MAX_SAFE_INTEGER)) {
        throw new Error("ZIP offset or size exceeds the browser's safe integer range.");
    }
    return Number(value);
}

function findEocd(bytes) {
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    for (let offset = bytes.byteLength - 22; offset >= Math.max(0, bytes.byteLength - 65_557); offset--) {
        if (view.getUint32(offset, true) === EOCD_SIGNATURE) {
            const commentLength = view.getUint16(offset + 20, true);
            if (offset + 22 + commentLength === bytes.byteLength) return offset;
        }
    }
    throw new Error("ZIP end-of-central-directory record was not found.");
}

function normalizeEntryPath(raw) {
    const path = raw.replace(/\\/g, "/");
    if (!path || path.startsWith("/") || /^[a-zA-Z]:/.test(path) || path.includes("\0")) {
        throw new Error("Archive contains a rooted or invalid entry path.");
    }
    const parts = path.split("/").filter(Boolean);
    if (!parts.length || parts.some(part => part === "." || part === ".." || part.includes(":"))) {
        throw new Error("Archive contains an unsafe path traversal entry.");
    }
    return parts.join("/");
}

function parseZip64Extra(extra, needs) {
    let cursor = 0;
    while (cursor + 4 <= extra.length) {
        const id = extra.getUint16(cursor, true);
        const length = extra.getUint16(cursor + 2, true);
        cursor += 4;
        if (cursor + length > extra.length) throw new Error("Malformed ZIP extra field.");
        if (id === 0x0001) {
            let position = cursor;
            const end = cursor + length;
            const result = { uncompressedSize: null, compressedSize: null, localOffset: null, diskStart: null };
            for (const field of ["uncompressedSize", "compressedSize", "localOffset", "diskStart"]) {
                if (!needs[field]) continue;
                const width = field === "diskStart" ? 4 : 8;
                if (position + width > end) throw new Error("Incomplete ZIP64 extended information.");
                result[field] = width === 4 ? extra.getUint32(position, true) : readU64(extra, position);
                position += width;
            }
            return result;
        }
        cursor += length;
    }
    if (Object.values(needs).some(Boolean)) throw new Error("ZIP64 entry is missing its ZIP64 extra field.");
    return {};
}

async function parseCentralDirectoryOffThread(centralBytes, archiveFile, archiveSize, centralOffset, entryCount) {
    if (typeof Worker === "undefined") {
        throw new Error("This browser does not support the background Rust route indexer.");
    }
    return new Promise((resolve, reject) => {
        const worker = new Worker(new URL("./route-indexer-wasm-worker.js?v=rust-wasm-index-v3", import.meta.url), { type: "module" });
        const cleanup = () => worker.terminate();
        worker.onmessage = event => {
            cleanup();
            if (event.data?.ok) resolve(event.data.index);
            else reject(new Error(event.data?.error || "Rust route indexer failed."));
        };
        worker.onerror = event => {
            cleanup();
            reject(new Error("Rust route-indexer worker failed: " + (event.message || "unknown worker error")));
        };
        worker.postMessage({
            centralBuffer: centralBytes.buffer,
            archiveSize,
            centralOffset,
            entryCount,
            archiveFile
        }, [centralBytes.buffer]);
    });
}

export async function inspectArchive(id, profileId = "default") {
    validateId(id);
    if (!navigator.storage?.getDirectory) throw new Error("OPFS is unavailable in this browser.");
    const root = await navigator.storage.getDirectory();
    // Ensure profile directories exist; missing OPFS directories otherwise surface as
    // opaque NotFoundError failures during bundled-route indexing.
    const directory = await resolveArchiveDirectory(root, id, profileId);
    const metadataFile = await (await directory.getFileHandle(id + ".json")).getFile();
    const metadata = JSON.parse(await metadataFile.text());
    if (validateId(metadata.id) !== id) throw new Error("Staged archive metadata does not match its identifier.");
    const archiveFile = await (await directory.getFileHandle(id + ".zip")).getFile();
    if (archiveFile.size !== metadata.sizeBytes) throw new Error("Staged archive size does not match its metadata.");
    if (archiveFile.size < 22) throw new Error("The staged file is too small to be a ZIP archive.");

    // Reuse a persisted index from the earlier successful scan. Validate every
    // descriptor against the current archive bounds and path rules before use.
    // Entry CRCs and decompressed lengths are still checked when individual files
    // are read, so this avoids repeatedly scanning all ZIP local headers.
    try {
        const savedHandle = await directory.getFileHandle(id + ".index.json");
        const savedIndex = JSON.parse(await (await savedHandle.getFile()).text());
        const entriesByPath = await validateStoredIndex(savedIndex, id, archiveFile.size);
        const entries = savedIndex.entries;
        const totalUncompressedBytes = entries.reduce((sum, entry) => sum + entry.uncompressedSize, 0);
        if (!Number.isSafeInteger(totalUncompressedBytes)) throw new Error("Stored index total size is invalid.");
        archiveContextCache.delete(profileDirectoryName(profileId) + ":" + id);
        const context = { index: savedIndex, entriesByPath, archiveFile };
        archiveContextCache.set(profileDirectoryName(profileId) + ":" + id, context);
        while (archiveContextCache.size > MAX_CACHED_ARCHIVE_CONTEXTS) {
            const oldestId = archiveContextCache.keys().next().value;
            if (oldestId === undefined) break;
            archiveContextCache.delete(oldestId);
        }
        return {
            id,
            fileName: metadata.fileName,
            archiveSizeBytes: archiveFile.size,
            entryCount: entries.length,
            totalUncompressedBytes,
            routeFiles: entries.filter(entry => entry.path.toLowerCase().endsWith(".trk")).map(entry => entry.path)
        };
    } catch (error) {
        // Missing or invalid persisted indexes are rebuilt from the archive below.
        if (error?.name !== "NotFoundError" && !(error instanceof SyntaxError)) {
            // A corrupted descriptor file is not trusted; rebuilding is safe.
        }
    }

    const tailStart = Math.max(0, archiveFile.size - 65_557);
    const tail = new Uint8Array(await archiveFile.slice(tailStart).arrayBuffer());
    const eocdOffset = findEocd(tail);
    const eocd = new DataView(tail.buffer, tail.byteOffset, tail.byteLength);
    const diskNumber = eocd.getUint16(eocdOffset + 4, true);
    const centralDisk = eocd.getUint16(eocdOffset + 6, true);
    let entriesOnDisk = eocd.getUint16(eocdOffset + 8, true);
    let entryCount = eocd.getUint16(eocdOffset + 10, true);
    let centralSize = eocd.getUint32(eocdOffset + 12, true);
    let centralOffset = eocd.getUint32(eocdOffset + 16, true);

    if (diskNumber !== 0 || centralDisk !== 0 || entriesOnDisk !== entryCount) throw new Error("Multi-disk ZIP archives are not supported.");
    if (entryCount === UINT16_MAX || centralSize === UINT32_MAX || centralOffset === UINT32_MAX) {
        const locatorAbsolute = tailStart + eocdOffset - 20;
        if (locatorAbsolute < 0) throw new Error("ZIP64 locator is missing.");
        const locatorBytes = new DataView(await archiveFile.slice(locatorAbsolute, locatorAbsolute + 20).arrayBuffer());
        if (locatorBytes.getUint32(0, true) !== ZIP64_LOCATOR_SIGNATURE || locatorBytes.getUint32(4, true) !== 0 ||
            locatorBytes.getUint32(16, true) !== 1) {
            throw new Error("Invalid or multi-disk ZIP64 locator.");
        }
        const zip64Offset = readU64(locatorBytes, 8);
        const zip64Header = new DataView(await archiveFile.slice(zip64Offset, zip64Offset + 56).arrayBuffer());
        if (zip64Header.getUint32(0, true) !== ZIP64_EOCD_SIGNATURE) throw new Error("ZIP64 end record is invalid.");
        if (zip64Header.getUint32(16, true) !== 0 || zip64Header.getUint32(20, true) !== 0) {
            throw new Error("Multi-disk ZIP64 archives are not supported.");
        }
        const entriesOnDisk = readU64(zip64Header, 24);
        entryCount = readU64(zip64Header, 32);
        if (entriesOnDisk !== entryCount) throw new Error("Split ZIP64 archives are not supported.");
        centralSize = readU64(zip64Header, 40);
        centralOffset = readU64(zip64Header, 48);
    }

    if (entryCount > MAX_ENTRIES) throw new Error("Archive contains more than " + MAX_ENTRIES + " entries.");
    if (centralSize > MAX_CENTRAL_DIRECTORY_BYTES) throw new Error("ZIP central directory exceeds the 256 MiB indexing limit.");
    const centralEnd = centralOffset + centralSize;
    if (!Number.isSafeInteger(centralEnd) || centralEnd > archiveFile.size) {
        throw new Error("ZIP central directory extends beyond the archive or safe offset range.");
    }
    const centralBytes = new Uint8Array(await archiveFile.slice(centralOffset, centralOffset + centralSize).arrayBuffer());
    const parsedIndex = await parseCentralDirectoryOffThread(centralBytes, archiveFile, archiveFile.size, centralOffset, entryCount);
    const entries = parsedIndex.entries;
    const totalUncompressed = parsedIndex.totalUncompressedBytes;
    const indexHandle = await directory.getFileHandle(id + ".index.json", { create: true });
    const indexWriter = await indexHandle.createWritable();
    try {
        await indexWriter.write(JSON.stringify({ version: 1, id, entries }));
        await indexWriter.close();
    } catch (error) {
        await indexWriter.abort().catch(() => {});
        throw error;
    }
    // Re-indexing an existing archive must not leave a stale in-memory
    // descriptor map pointing at the previous persisted index/File snapshot.
    archiveContextCache.delete(profileDirectoryName(profileId) + ":" + id);
    return {
        id,
        fileName: metadata.fileName,
        archiveSizeBytes: archiveFile.size,
        entryCount: entries.length,
        totalUncompressedBytes: totalUncompressed,
        routeFiles: entries.filter(entry => entry.path.toLowerCase().endsWith(".trk")).map(entry => entry.path)
    };
}


// Entry descriptors are persisted separately from the ZIP so later reads do not
// need to rescan a potentially multi-gigabyte archive.
/**
 * Validate the persisted index independently of the archive scan. OPFS contents
 * can outlive a tab and may be truncated or modified, so never trust cached
 * offsets merely because inspectArchive produced them previously.
 */
export async function validateStoredIndex(index, id, archiveSize) {
    if (!index || index.version !== 1 || validateId(index.id) !== id ||
        !Array.isArray(index.entries) || index.entries.length > MAX_ENTRIES ||
        !Number.isSafeInteger(archiveSize) || archiveSize < 22) {
        throw new Error("Stored ZIP index is invalid or belongs to another archive.");
    }

    const entriesByPath = new Map();
    const dataRanges = [];
    for (const entry of index.entries) {
        if (!entry || typeof entry.path !== "string" ||
            normalizeEntryPath(entry.path) !== entry.path ||
            !Number.isSafeInteger(entry.uncompressedSize) || entry.uncompressedSize < 0 ||
            entry.uncompressedSize > 30_000_000_000 ||
            !Number.isSafeInteger(entry.compressedSize) || entry.compressedSize < 0 ||
            entry.compressedSize > 30_000_000_000 ||
            !Number.isSafeInteger(entry.dataOffset) || entry.dataOffset < 30 ||
            !Number.isSafeInteger(entry.dataOffset + entry.compressedSize) ||
            entry.dataOffset + entry.compressedSize > archiveSize ||
            !Number.isInteger(entry.compressionMethod) ||
            (entry.compressionMethod !== 0 && entry.compressionMethod !== 8) ||
            !Number.isInteger(entry.crc32) || entry.crc32 < 0 || entry.crc32 > UINT32_MAX) {
            throw new Error("Stored ZIP index contains an invalid entry descriptor.");
        }
        const key = entry.path.toLocaleLowerCase("en-US");
        if (entriesByPath.has(key)) throw new Error("Stored ZIP index contains duplicate virtual paths.");
        entriesByPath.set(key, entry);
        if (entry.compressedSize > 0) {
            dataRanges.push({ start: entry.dataOffset, end: entry.dataOffset + entry.compressedSize, path: entry.path });
        }
        if ((entriesByPath.size % INDEX_YIELD_INTERVAL) === 0) await yieldToBrowser();
    }

    await yieldToBrowser();
    dataRanges.sort((a, b) => a.start - b.start);
    for (let position = 1; position < dataRanges.length; position++) {
        if (dataRanges[position].start < dataRanges[position - 1].end) {
            throw new Error("Stored ZIP index contains overlapping entry data: " +
                dataRanges[position - 1].path + " and " + dataRanges[position].path);
        }
    }
    return entriesByPath;
}

async function readStoredIndex(directory, id, profileId) {
    const cacheKey = profileDirectoryName(profileId) + ":" + id;
    const cached = archiveContextCache.get(cacheKey);
    if (cached) {
        // Refresh insertion order so the least recently used route index is
        // evicted first when the bounded context cache is full.
        archiveContextCache.delete(cacheKey);
        archiveContextCache.set(cacheKey, cached);
        return cached;
    }

    const handle = await directory.getFileHandle(id + ".index.json");
    const index = JSON.parse(await (await handle.getFile()).text());
    const metadata = JSON.parse(await (await directory.getFileHandle(id + ".json")).getFile().then(file => file.text()));
    const archiveFile = await (await directory.getFileHandle(id + ".zip")).getFile();
    if (validateId(metadata.id) !== id ||
        !Number.isSafeInteger(metadata.sizeBytes) || metadata.sizeBytes <= 0 ||
        archiveFile.size !== metadata.sizeBytes) {
        throw new Error("Staged archive or metadata does not match the stored index.");
    }

    const entriesByPath = await validateStoredIndex(index, id, archiveFile.size);
    const context = { index, entriesByPath, archiveFile };
    archiveContextCache.set(cacheKey, context);
    while (archiveContextCache.size > MAX_CACHED_ARCHIVE_CONTEXTS) {
        const oldestId = archiveContextCache.keys().next().value;
        if (oldestId === undefined) break;
        archiveContextCache.delete(oldestId);
    }
    return context;
}

/** Releases the in-memory ZIP index and File reference for an imported route. */
export function releaseArchiveContext(id, profileId = "default") {
    validateId(id);
    return archiveContextCache.delete(profileDirectoryName(profileId) + ":" + id);
}

/** Clears all cached route index contexts, for application shutdown or route reset. */
export function clearArchiveContextCache() {
    archiveContextCache.clear();
}

export async function listEntries(id, profileId = "default") {
    validateId(id);
    const root = await navigator.storage.getDirectory();
    const directory = await resolveArchiveDirectory(root, id, profileId);
    const index = await readStoredIndex(directory, id, profileId);
    return index.index.entries.map(entry => entry.path);
}

export async function listEntryDescriptors(id, profileId = "default") {
    validateId(id);
    const root = await navigator.storage.getDirectory();
    const directory = await resolveArchiveDirectory(root, id, profileId);
    const index = await readStoredIndex(directory, id, profileId);
    return index.index.entries.map(entry => ({
        path: entry.path,
        uncompressedSize: entry.uncompressedSize
    }));
}

const crcTable = (() => {
    const table = new Uint32Array(256);
    for (let n = 0; n < 256; n++) {
        let value = n;
        for (let bit = 0; bit < 8; bit++) value = (value & 1) ? (0xedb88320 ^ (value >>> 1)) : (value >>> 1);
        table[n] = value >>> 0;
    }
    return table;
})();

async function readValidatedEntryBlob(id, requestedPath, profileId, maximumBytes = Number.MAX_SAFE_INTEGER) {
    validateId(id);
    const normalized = normalizeEntryPath(requestedPath);
    // inspectArchive() primes this validated context before extraction starts.
    // Reuse it directly for every entry: resolving OPFS directories and file handles
    // thousands of times adds avoidable asynchronous work to the post-index phase.
    const cacheKey = profileDirectoryName(profileId) + ":" + id;
    let context = archiveContextCache.get(cacheKey);
    if (context) {
        // Keep the active route index hot in the bounded LRU cache.
        archiveContextCache.delete(cacheKey);
        archiveContextCache.set(cacheKey, context);
    } else {
        const root = await navigator.storage.getDirectory();
        const directory = await resolveArchiveDirectory(root, id, profileId);
        context = await readStoredIndex(directory, id, profileId);
    }
    const key = normalized.toLocaleLowerCase("en-US");
    const entry = context.entriesByPath.get(key);
    if (!entry) throw new Error("Archive entry was not found: " + normalized);
    if (!Number.isSafeInteger(maximumBytes) || maximumBytes <= 0 || entry.uncompressedSize > maximumBytes) {
        throw new Error("ZIP entry exceeds the " + maximumBytes + "-byte read limit: " + normalized);
    }

    const archive = context.archiveFile;
    if (!Number.isSafeInteger(entry.dataOffset + entry.compressedSize) ||
        entry.dataOffset + entry.compressedSize > archive.size) {
        throw new Error("Staged archive or indexed entry boundaries are invalid.");
    }

    let stream = archive.slice(entry.dataOffset, entry.dataOffset + entry.compressedSize).stream();
    if (entry.compressionMethod === 8) {
        if (typeof DecompressionStream === "undefined") throw new Error("This browser does not support streaming ZIP deflate decompression.");
        try {
            stream = stream.pipeThrough(new DecompressionStream("deflate-raw"));
        } catch (error) {
            throw new Error("This browser cannot decode raw DEFLATE ZIP entries: " + error.message);
        }
    } else if (entry.compressionMethod !== 0) {
        throw new Error("Unsupported ZIP compression method " + entry.compressionMethod + ".");
    }

    let crc = 0xffffffff;
    let total = 0;
    const verifier = new TransformStream({
        transform(chunk, controller) {
            const bytes = chunk instanceof Uint8Array ? chunk : new Uint8Array(chunk);
            total += bytes.byteLength;
            if (!Number.isSafeInteger(total) || total > entry.uncompressedSize) {
                throw new Error("ZIP entry expanded beyond its declared size: " + entry.path);
            }
            for (let i = 0; i < bytes.length; i++) crc = crcTable[(crc ^ bytes[i]) & 0xff] ^ (crc >>> 8);
            controller.enqueue(bytes);
        },
        flush() {
            const actualCrc = (crc ^ 0xffffffff) >>> 0;
            if (total !== entry.uncompressedSize || actualCrc !== entry.crc32) {
                throw new Error("ZIP entry size or CRC-32 validation failed: " + entry.path);
            }
        }
    });
    const validatedBlob = await new Response(stream.pipeThrough(verifier)).blob();
    if (!(validatedBlob instanceof Blob)) {
        throw new Error("ZIP entry could not be materialized as a browser Blob: " + entry.path);
    }
    return validatedBlob;
}

/**
 * Read a small metadata entry directly as bytes. This avoids routing a tiny
 * route metadata file through Blazor's JS-stream-reference bridge.
 */
/**
 * Read a bounded group of ZIP entries in one JS interop call.
 * The result is a packed byte array: repeated little-endian uint32 length + bytes.
 * Keeping batches small avoids thousands of Blazor interop round trips while
 * bounding temporary memory independently of the total route size.
 */
export async function readEntryBatchBytes(
    id, requestedPaths, profileId = "default",
    maximumEntryBytes = 256 * 1024 * 1024,
    maximumBatchBytes = 8 * 1024 * 1024
) {
    validateId(id);
    if (!Array.isArray(requestedPaths) || requestedPaths.length === 0 || requestedPaths.length > 32)
        throw new Error("Route-entry batch must contain between 1 and 32 paths.");
    if (!Number.isSafeInteger(maximumEntryBytes) || maximumEntryBytes <= 0 ||
        !Number.isSafeInteger(maximumBatchBytes) || maximumBatchBytes <= 0)
        throw new Error("Route-entry batch limits are invalid.");

    const cacheKey = profileDirectoryName(profileId) + ":" + id;
    let context = archiveContextCache.get(cacheKey);
    if (!context) {
        const root = await navigator.storage.getDirectory();
        const directory = await resolveArchiveDirectory(root, id, profileId);
        context = await readStoredIndex(directory, id, profileId);
    }
    const entries = requestedPaths.map(path => {
        const normalized = normalizeEntryPath(path);
        const entry = context.entriesByPath.get(normalized.toLocaleLowerCase("en-US"));
        if (!entry) throw new Error("Archive entry was not found: " + normalized);
        if (!Number.isSafeInteger(entry.uncompressedSize) || entry.uncompressedSize > maximumEntryBytes)
            throw new Error("ZIP entry exceeds the configured batch-entry limit: " + normalized);
        return entry;
    });

    const worker = getEntryReaderWorker();
    if (!entryReaderRegisteredArchives.has(cacheKey)) {
        // File is structured-cloned as a lightweight immutable handle; its archive
        // bytes are read and decompressed only inside the dedicated worker.
        worker.postMessage({ type: "register", key: cacheKey, archiveFile: context.archiveFile });
        entryReaderRegisteredArchives.add(cacheKey);
    }

    const requestId = ++entryReaderRequestId;
    return new Promise((resolve, reject) => {
        entryReaderPending.set(requestId, { resolve, reject });
        try {
            worker.postMessage({
                type: "read-batch",
                requestId,
                key: cacheKey,
                entries,
                maximumEntryBytes,
                maximumBatchBytes
            });
        } catch (error) {
            entryReaderPending.delete(requestId);
            reject(error);
        }
    });
}

export async function readEntryBytes(id, requestedPath, profileId = "default", maximumBytes = 16 * 1024 * 1024) {
    const displayPath = String(requestedPath ?? "(unknown entry)");
    try {
        const blob = await readValidatedEntryBlob(id, requestedPath, profileId, maximumBytes);
        return new Uint8Array(await blob.arrayBuffer());
    } catch (error) {
        const name = error?.name ?? "Error";
        const message = error?.message ?? String(error);
        throw new Error("OPFS route-entry read failed for " + displayPath + " [" + name + "]: " + message);
    }
}


