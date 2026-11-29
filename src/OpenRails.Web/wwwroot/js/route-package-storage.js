import { releaseArchiveContext } from "./route-package-indexer.js";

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
const PROGRESS_INTERVAL_BYTES = 16 * 1024 * 1024;

function safeDisplayName(value) {
    const name = String(value ?? "route.zip").replace(/[\/\0-\x1f]/g, "_").replace(/\\/g, "_").trim();
    return name.length > 180 ? name.slice(-180) : (name || "route.zip");
}

export async function storeArchive(streamReference, originalName, expectedBytes, maxBytes, quotaMarginBytes, progress, profileId = "default") {
    if (!("storage" in navigator) || typeof navigator.storage.getDirectory !== "function") {
        throw new Error("This browser does not support the Origin Private File System (OPFS) required for large route archives.");
    }
    if (!Number.isSafeInteger(maxBytes) || maxBytes <= 0 ||
        !Number.isSafeInteger(quotaMarginBytes) || quotaMarginBytes < 0 ||
        !Number.isSafeInteger(expectedBytes) || expectedBytes <= 0 ||
        expectedBytes > maxBytes || !Number.isSafeInteger(expectedBytes + quotaMarginBytes)) {
        throw new Error("The selected archive size or storage limit is invalid.");
    }
    if (!progress || typeof progress.invokeMethodAsync !== "function") {
        throw new Error("Upload progress reporting is unavailable. Refresh the application and retry.");
    }

    const estimate = await navigator.storage.estimate();
    const available = Number.isFinite(estimate.quota) && Number.isFinite(estimate.usage)
        ? Math.max(0, estimate.quota - estimate.usage)
        : null;
    if (available !== null && available < expectedBytes + quotaMarginBytes) {
        const freeGb = (available / 1_000_000_000).toFixed(2);
        const requiredGb = ((expectedBytes + quotaMarginBytes) / 1_000_000_000).toFixed(2);
        throw new Error(`Not enough browser storage: approximately ${freeGb} GB available, ${requiredGb} GB required including safety margin.`);
    }

    let persistentStorageGranted = false;
    if (typeof navigator.storage.persist === "function") {
        try { persistentStorageGranted = await navigator.storage.persist(); } catch { /* best effort */ }
    }

    const directory = await navigator.storage.getDirectory();
    const packageDirectory = await getProfileDirectory(directory, profileId, true);
    const id = crypto.randomUUID();
    const archiveName = `${id}.zip`;
    const metadataName = `${id}.json`;
    const archiveHandle = await packageDirectory.getFileHandle(archiveName, { create: true });
    let writer;
    let completed = false;
    let transferred = 0;
    let nextProgress = PROGRESS_INTERVAL_BYTES;

    try {
        writer = await archiveHandle.createWritable({ keepExistingData: false });
        const sourceStream = await streamReference.stream();
        if (!sourceStream || typeof sourceStream.getReader !== "function") {
            throw new Error("Blazor did not provide a readable upload stream. Refresh the application and retry the route import.");
        }
        const reader = sourceStream.getReader();
        try {
            while (true) {
                const { value, done } = await reader.read();
                if (done) break;
                if (!(value instanceof Uint8Array)) {
                    throw new Error("The browser stream returned an invalid data chunk.");
                }
                transferred += value.byteLength;
                if (transferred > expectedBytes || transferred > maxBytes) {
                    throw new Error("The selected archive exceeded its declared size or the 30 GB limit.");
                }
                await writer.write(value);
                if (transferred >= nextProgress) {
                    await progress.invokeMethodAsync("Report", transferred, expectedBytes);
                    nextProgress = transferred + PROGRESS_INTERVAL_BYTES;
                }
            }
        } catch (error) {
            try { await reader.cancel(error); } catch { /* preserve the original failure */ }
            throw error;
        } finally {
            reader.releaseLock();
        }

        if (transferred !== expectedBytes) {
            throw new Error(`Upload ended early: received ${transferred} of ${expectedBytes} bytes.`);
        }
        await writer.close();
        writer = null;

        const metadata = {
            id,
            fileName: safeDisplayName(originalName),
            archiveName,
            sizeBytes: transferred,
            createdUtc: new Date().toISOString(),
            persistentStorageGranted
        };
        const metadataHandle = await packageDirectory.getFileHandle(metadataName, { create: true });
        let metadataWriter;
        try {
            metadataWriter = await metadataHandle.createWritable();
            await metadataWriter.write(JSON.stringify(metadata));
            await metadataWriter.close();
            metadataWriter = null;
        } catch (error) {
            try { if (metadataWriter) await metadataWriter.abort(); } catch { /* preserve the write failure */ }
            throw error;
        }
        // Treat a failed final progress callback as a failed import so the
        // archive and metadata are rolled back instead of leaving a hidden package.
        await progress.invokeMethodAsync("Report", transferred, expectedBytes);
        completed = true;

        return {
            id,
            fileName: metadata.fileName,
            sizeBytes: transferred,
            persistentStorageGranted
        };
    } finally {
        if (!completed) {
            try { if (writer) await writer.abort(); } catch { /* ignore cleanup errors */ }
            try { await packageDirectory.removeEntry(archiveName); } catch { /* ignore cleanup errors */ }
            try { await packageDirectory.removeEntry(metadataName); } catch { /* ignore cleanup errors */ }
        }
    }
}

function validateArchiveId(id) {
    if (typeof id !== "string" || !/^[0-9a-f-]{36}$/i.test(id)) {
        throw new Error("Invalid staged archive identifier.");
    }
    return id;
}

export async function listArchives(profileId = "default") {
    if (!("storage" in navigator) || typeof navigator.storage.getDirectory !== "function") {
        return [];
    }
    const root = await navigator.storage.getDirectory();
    let directory;
    try {
        directory = await getProfileDirectory(root, profileId);
    } catch (error) {
        if (error?.name === "NotFoundError") return [];
        throw error;
    }

    const packages = [];
    for await (const [name, handle] of directory.entries()) {
        if (!name.endsWith(".json") || handle.kind !== "file") continue;
        try {
            const metadata = JSON.parse(await (await handle.getFile()).text());
            const id = validateArchiveId(metadata.id);
            const archiveName = `${id}.zip`;
            const recordedSize = Number(metadata.sizeBytes);
            if (!Number.isSafeInteger(recordedSize) || recordedSize <= 0) continue;
            const archiveHandle = await directory.getFileHandle(archiveName);
            const archiveFile = await archiveHandle.getFile();
            if (archiveFile.size !== recordedSize) continue;
            packages.push({
                id,
                fileName: safeDisplayName(metadata.fileName),
                sizeBytes: recordedSize,
                persistentStorageGranted: metadata.persistentStorageGranted === true
            });
        } catch {
            // Ignore stale or incomplete metadata records.
        }
    }
    return packages.sort((a, b) => a.fileName.localeCompare(b.fileName));
}

export async function deleteArchive(id, profileId = "default") {
    const safeId = validateArchiveId(id);
    releaseArchiveContext(safeId, profileId);
    const root = await navigator.storage.getDirectory();
    const directory = await getProfileDirectory(root, profileId);
    for (const suffix of [".zip", ".json", ".index.json"]) {
        try {
            await directory.removeEntry(`${safeId}${suffix}`);
        } catch (error) {
            if (error?.name !== "NotFoundError") throw error;
        }
    }
}
