import init, { parse_central_directory } from "../wasm/route-indexer/route_indexer.js";

let initialized;
self.onmessage = async event => {
    try {
        initialized ??= init();
        await initialized;
        const { centralBuffer, archiveSize, centralOffset, entryCount } = event.data ?? {};
        if (!(centralBuffer instanceof ArrayBuffer)) throw new Error("Central-directory buffer is missing.");
        const centralBytes = new Uint8Array(centralBuffer);
        const index = parse_central_directory(centralBytes, BigInt(archiveSize), BigInt(centralOffset), entryCount);
        self.postMessage({ ok: true, index });
    } catch (error) {
        self.postMessage({ ok: false, error: error?.message ?? String(error) });
    }
};
