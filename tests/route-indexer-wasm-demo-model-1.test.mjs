import assert from "node:assert/strict";
import { open, readFile } from "node:fs/promises";
import { initSync, parse_central_directory } from "../src/OpenRails.Web/wwwroot/wasm/route-indexer/route_indexer.js";

const [archivePath, expectedIndexPath] = process.argv.slice(2);
if (!archivePath || !expectedIndexPath) throw new Error("Usage: node route-indexer-wasm-demo-model-1.test.mjs <zip> <trusted-index.json>");

const wasm = await readFile(new URL("../src/OpenRails.Web/wwwroot/wasm/route-indexer/route_indexer_bg.wasm", import.meta.url));
initSync({ module: wasm });
const handle = await open(archivePath, "r");
try {
    const stat = await handle.stat();
    const tailLength = Math.min(stat.size, 65_557);
    const tail = Buffer.alloc(tailLength);
    await handle.read(tail, 0, tailLength, stat.size - tailLength);
    let eocd = -1;
    for (let p = tail.length - 22; p >= 0; p--) {
        if (tail.readUInt32LE(p) === 0x06054b50 && p + 22 + tail.readUInt16LE(p + 20) === tail.length) {
            eocd = p;
            break;
        }
    }
    assert.notEqual(eocd, -1, "EOCD must exist");
    let count = tail.readUInt16LE(eocd + 10);
    let centralSize = tail.readUInt32LE(eocd + 12);
    let centralOffset = tail.readUInt32LE(eocd + 16);
    if (count === 0xffff || centralSize === 0xffffffff || centralOffset === 0xffffffff) {
        const locatorPosition = stat.size - tailLength + eocd - 20;
        const locator = Buffer.alloc(20);
        await handle.read(locator, 0, 20, locatorPosition);
        assert.equal(locator.readUInt32LE(0), 0x07064b50, "ZIP64 locator");
        const zip64Offset = Number(locator.readBigUInt64LE(8));
        const record = Buffer.alloc(56);
        await handle.read(record, 0, 56, zip64Offset);
        assert.equal(record.readUInt32LE(0), 0x06064b50, "ZIP64 EOCD");
        count = Number(record.readBigUInt64LE(32));
        centralSize = Number(record.readBigUInt64LE(40));
        centralOffset = Number(record.readBigUInt64LE(48));
    }
    const central = Buffer.alloc(centralSize);
    await handle.read(central, 0, centralSize, centralOffset);
    const parsed = parse_central_directory(new Uint8Array(central), BigInt(stat.size), BigInt(centralOffset), count);
    const expected = JSON.parse(await (await import("node:fs/promises")).readFile(expectedIndexPath, "utf8"));
    assert.equal(parsed.entryCount, expected.entries.length, "Rust/WASM file count must match trusted Python index");
    assert.equal(Number(parsed.totalUncompressedBytes),
        expected.entries.reduce((sum, entry) => sum + entry.uncompressedSize, 0),
        "Rust/WASM expanded byte total must match trusted Python index");
    const expectedPaths = new Set(expected.entries.map(entry => entry.path));
    for (const entry of parsed.entries) {
        assert.ok(expectedPaths.has(entry.path), "Unexpected Rust/WASM path: " + entry.path);
        expectedPaths.delete(entry.path);
    }
    assert.equal(expectedPaths.size, 0, "Rust/WASM index must include every trusted route path");
    console.log("Rust/WASM Demo Model 1 index verified:", parsed.entryCount, "files");
} finally {
    await handle.close();
}
