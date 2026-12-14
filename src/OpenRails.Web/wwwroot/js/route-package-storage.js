import { releaseArchiveContext, validateStoredIndex } from "./route-package-indexer.js";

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
    if (profileId == null || profileId === "") profileId = "default";
    profileDirectoryName(profileId);
    if (!("storage" in navigator) || typeof navigator.storage.getDirectory !== "function") return [];
    const root = await navigator.storage.getDirectory();
    const directories = [];
    try { directories.push(await getProfileDirectory(root, profileId)); }
    catch (error) { if (error?.name !== "NotFoundError") throw error; }
    // Read pre-profile Default archives in place; never copy or re-upload the ZIP.
    if (profileId === "default") {
        try {
            const legacy = await root.getDirectoryHandle(DIRECTORY_NAME);
            if (!directories.includes(legacy)) directories.push(legacy);
        } catch (error) { if (error?.name !== "NotFoundError") throw error; }
    }
    const packages = new Map();
    let scannedEntries = 0;
    const yieldToBrowser = () => new Promise(resolve => setTimeout(resolve, 0));
    for (const directory of directories) {
        const metadataById = new Map();
        for await (const [name, handle] of directory.entries()) {
            if (++scannedEntries % 128 === 0) await yieldToBrowser();
            if (!name.endsWith(".json") || name.endsWith(".index.json") || handle.kind !== "file") continue;
            try {
                const metadata = JSON.parse(await (await handle.getFile()).text());
                const id = validateArchiveId(metadata.id);
                metadataById.set(id, metadata);
            } catch { /* A damaged metadata file can be rebuilt from its matching ZIP. */ }
        }
        for await (const [name, handle] of directory.entries()) {
            if (++scannedEntries % 128 === 0) await yieldToBrowser();
            if (!name.toLowerCase().endsWith(".zip") || handle.kind !== "file") continue;
            const id = name.slice(0, -4);
            try { validateArchiveId(id); } catch { continue; }
            const archiveFile = await handle.getFile();
            if (archiveFile.size <= 0) continue;
            let metadata = metadataById.get(id);
            if (!metadata || Number(metadata.sizeBytes) !== archiveFile.size) {
                // Recover an archive whose metadata was interrupted or corrupted.
                // The ZIP remains untouched; only its small descriptor is recreated.
                metadata = {
                    id, fileName: safeDisplayName(metadata?.fileName || "Recovered route package.zip"),
                    archiveName: name, sizeBytes: archiveFile.size,
                    createdUtc: new Date(archiveFile.lastModified || Date.now()).toISOString(),
                    persistentStorageGranted: false, recoveredMetadata: true
                };
                const metadataHandle = await directory.getFileHandle(id + ".json", { create: true });
                const writer = await metadataHandle.createWritable();
                try { await writer.write(JSON.stringify(metadata)); await writer.close(); }
                catch (error) { try { await writer.abort(); } catch { /* preserve original error */ } throw error; }
            }
            packages.set(id, { id, fileName: safeDisplayName(metadata.fileName),
                sizeBytes: archiveFile.size, persistentStorageGranted: metadata.persistentStorageGranted === true,
                source: typeof metadata.source === "string" ? metadata.source : null });
        }
    }
    return [...packages.values()].sort((a, b) => a.fileName.localeCompare(b.fileName));
}

export async function deleteArchive(id, profileId = "default") {
    const safeId = validateArchiveId(id);
    releaseArchiveContext(safeId, profileId);
    const root = await navigator.storage.getDirectory();
    const directories = [await getProfileDirectory(root, profileId)];
    if (profileId === "default") {
        try {
            const legacy = await root.getDirectoryHandle(DIRECTORY_NAME);
            if (!directories.includes(legacy)) directories.push(legacy);
        } catch (error) {
            if (error?.name !== "NotFoundError") throw error;
        }
    }
    for (const directory of directories) {
        for (const suffix of [".zip", ".json", ".index.json"]) {
            try {
                await directory.removeEntry(`${safeId}${suffix}`);
            } catch (error) {
                if (error?.name !== "NotFoundError") throw error;
            }
        }
    }
}

const DEMO_MODEL1_URL = new URL("../DemoModel1.zip", import.meta.url).href;
const DEMO_MODEL1_INDEX_URL = new URL("../DemoModel1.index.json", import.meta.url).href;
const DEMO_MODEL1_COOKIE = "portedopenrails_demo_model1_seen";

function readCookie(name) {
    const prefix = name + "=";
    return document.cookie.split(";").map(value => value.trim()).find(value => value.startsWith(prefix))?.slice(prefix.length) ?? null;
}
function writeCookie(name, value, maxAge = 31536000) {
    document.cookie = name + "=" + value + "; Max-Age=" + maxAge + "; Path=/; SameSite=Lax; Secure";
}

export async function getDemoModel1InstallState(profileId = "default") {
    const packages = await listArchives(profileId);
    const demoPackage = packages.find(item => item.fileName.toLowerCase() === "demomodel1.zip");
    const currentSource = "official-authorized-demo-route-full-stock-v2";
    const requiresUpgrade = Boolean(demoPackage && demoPackage.source !== currentSource);
    if (requiresUpgrade && demoPackage)
        await deleteArchive(demoPackage.id, profileId);
    const installed = Boolean(demoPackage && !requiresUpgrade);
    const seen = readCookie(DEMO_MODEL1_COOKIE) === "1";
    const dismissed = readCookie(DEMO_MODEL1_COOKIE + "_dismissed") === "1";
    if (!seen) writeCookie(DEMO_MODEL1_COOKIE, "1");
    return { installed, firstLaunch: !seen || requiresUpgrade,
        recoveryAvailable: seen && !installed && !dismissed && !requiresUpgrade,
        upgradeRequired: requiresUpgrade, dismissed };
}

export function dismissDemoModel1Recovery() {
    writeCookie(DEMO_MODEL1_COOKIE + "_dismissed", "1");
}

export async function installDemoModel1(profileId = "default", progress = null) {
    if (!(navigator.storage && typeof navigator.storage.getDirectory === "function"))
        throw new Error("This browser does not support private disk storage (OPFS).");
    const existing = (await listArchives(profileId)).find(item => item.fileName.toLowerCase() === "demomodel1.zip");
    if (existing) return existing;

    let persistentStorageGranted = false;
    if (typeof navigator.storage.persist === "function") {
        try { persistentStorageGranted = await navigator.storage.persist(); } catch { /* best effort */ }
    }
    const response = await fetch(DEMO_MODEL1_URL, { mode: "cors", credentials: "omit", cache: "no-cache" });
    if (!response.ok || !response.body)
        throw new Error("Demo Model 1 download failed (HTTP " + response.status + ").");
    const expectedLength = Number(response.headers.get("content-length"));
    if (Number.isFinite(expectedLength) && expectedLength > 0) {
        const estimate = await navigator.storage.estimate();
        const available = Number.isFinite(estimate.quota) && Number.isFinite(estimate.usage)
            ? Math.max(0, estimate.quota - estimate.usage) : null;
        if (available !== null && available < expectedLength + 64 * 1024 * 1024)
            throw new Error("Not enough browser storage is available for Demo Model 1.");
    }

    const root = await navigator.storage.getDirectory();
    const directory = await getProfileDirectory(root, profileId, true);
    const id = crypto.randomUUID();
    const archiveName = id + ".zip";
    const metadataName = id + ".json";
    const indexName = id + ".index.json";
    const handle = await directory.getFileHandle(archiveName, { create: true });
    let writer;
    let completed = false;
    let transferred = 0;
    try {
        writer = await handle.createWritable({ keepExistingData: false });
        const reader = response.body.getReader();
        try {
            while (true) {
                const { value, done } = await reader.read();
                if (done) break;
                transferred += value.byteLength;
                await writer.write(value);
                if (progress && typeof progress.invokeMethodAsync === "function")
                    await progress.invokeMethodAsync("Report", transferred, expectedLength || 0);
            }
        } finally {
            reader.releaseLock();
        }
        await writer.close();
        writer = null;

        // Fetch the CI-generated, ZIP-verified manifest. It contains both the
        // entry index and the SHA-256 of the exact bundled archive.
        const indexResponse = await fetch(DEMO_MODEL1_INDEX_URL, { mode: "cors", credentials: "omit", cache: "no-cache" });
        if (!indexResponse.ok)
            throw new Error("Demo Model 1 prebuilt index download failed (HTTP " + indexResponse.status + ").");
        const prebuilt = await indexResponse.json();
        if (!/^[a-f0-9]{64}$/i.test(prebuilt.archiveSha256 || ""))
            throw new Error("Demo Model 1 manifest does not contain a valid archive checksum.");

        const file = await (await handle.getFile()).arrayBuffer();
        const digest = Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256", file)))
            .map(value => value.toString(16).padStart(2, "0")).join("");
        if (digest !== prebuilt.archiveSha256.toLowerCase())
            throw new Error("Demo Model 1 checksum verification failed. The incomplete archive was discarded.");

        // Bind the verified index to this newly installed archive ID. This
        // avoids the first-run 4k-entry scan.
        const installedIndex = { version: 1, id, entries: prebuilt.entries };
        await validateStoredIndex(installedIndex, id, transferred);
        const indexHandle = await directory.getFileHandle(id + ".index.json", { create: true });
        const indexWriter = await indexHandle.createWritable();
        try {
            await indexWriter.write(JSON.stringify(installedIndex));
            await indexWriter.close();
        } catch (error) {
            try { await indexWriter.abort(); } catch { /* preserve original */ }
            throw error;
        }

        const metadata = {
            id, fileName: "DemoModel1.zip", archiveName, sizeBytes: transferred,
            createdUtc: new Date().toISOString(), persistentStorageGranted, source: "official-authorized-demo-route-full-stock-v2"
        };
        const metadataHandle = await directory.getFileHandle(metadataName, { create: true });
        const metadataWriter = await metadataHandle.createWritable();
        await metadataWriter.write(JSON.stringify(metadata));
        await metadataWriter.close();
        completed = true;
        writeCookie(DEMO_MODEL1_COOKIE, "1");
        return { id, fileName: metadata.fileName, sizeBytes: transferred, persistentStorageGranted };
    } finally {
        if (!completed) {
            try { if (writer) await writer.abort(); } catch { /* cleanup */ }
            try { await directory.removeEntry(archiveName); } catch { /* cleanup */ }
            try { await directory.removeEntry(metadataName); } catch { /* cleanup */ }
            try { await directory.removeEntry(indexName); } catch { /* cleanup */ }
        }
    }
}
