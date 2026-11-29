import assert from "node:assert/strict";
import { validateStoredIndex } from "../src/OpenRails.Web/wwwroot/js/route-package-indexer.js";

const id = "12345678-1234-4234-8234-123456789abc";
const validEntry = {
  path: "Demo Model 1/ROUTES/SCE/SCE.trk",
  uncompressedSize: 128,
  compressedSize: 64,
  compressionMethod: 8,
  crc32: 0x12345678,
  dataOffset: 64
};
const validIndex = () => ({ version: 1, id, entries: [{ ...validEntry }] });

const paths = validateStoredIndex(validIndex(), id, 4096);
assert.equal(paths.size, 1);
assert.equal(paths.get(validEntry.path.toLowerCase()).path, validEntry.path);

const invalid = (mutate, pattern) => {
  const index = validIndex();
  mutate(index);
  assert.throws(() => validateStoredIndex(index, id, 4096), pattern);
};

invalid(index => { index.entries[0].dataOffset = -1; }, /invalid entry descriptor/);
invalid(index => { index.entries[0].dataOffset = 4090; }, /invalid entry descriptor/);
invalid(index => { index.entries[0].compressionMethod = 12; }, /invalid entry descriptor/);
invalid(index => { index.entries[0].path = "../outside.trk"; }, /unsafe path traversal/);
invalid(index => { index.entries.push({ ...validEntry, path: "demo model 1/routes/sce/sce.trk" }); }, /duplicate virtual paths/);
invalid(index => {
  index.entries.push({ ...validEntry, path: "Demo Model 1/ROUTES/SCE/other.dat", dataOffset: 100 });
}, /overlapping entry data/);
assert.throws(() => validateStoredIndex(validIndex(), id, 0), /invalid or belongs/);
assert.throws(() => validateStoredIndex(validIndex(), "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa", 4096), /invalid or belongs/);

// The package loader consumes validated uncompressed sizes before allocating
// entry buffers, so it can reject an over-budget archive before large allocations.
const originalNavigator = Object.getOwnPropertyDescriptor(globalThis, "navigator");
const indexedArchiveId = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
const indexedProfileId = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const indexedEntries = [
  { ...validEntry, path: "route/terrain.dat", uncompressedSize: 4, compressedSize: 4, compressionMethod: 0, crc32: 0xd87f7e0c },
  { ...validEntry, path: "route/world.dat", dataOffset: 256, uncompressedSize: 8192 }
];
const archiveBytes = new Uint8Array(4096);
archiveBytes.set(new TextEncoder().encode("test"), 64);
const fakeFiles = new Map([
  [indexedArchiveId + ".index.json", new Blob([JSON.stringify({ version: 1, id: indexedArchiveId, entries: indexedEntries })])],
  [indexedArchiveId + ".json", new Blob([JSON.stringify({ id: indexedArchiveId, sizeBytes: 4096 })])],
  [indexedArchiveId + ".zip", new Blob([archiveBytes])]
]);
const fakeDirectory = {
  async getFileHandle(name) {
    const file = fakeFiles.get(name);
    if (!file) throw new Error("Unexpected file lookup: " + name);
    return { async getFile() { return file; } };
  }
};
const fakeProfilesDirectory = {
  async getDirectoryHandle(name) {
    assert.equal(name, indexedProfileId, "reads must enter the active installation-profile directory");
    return fakeDirectory;
  }
};
const fakePackagesDirectory = {
  async getDirectoryHandle(name) {
    assert.equal(name, "profiles", "reads must enter the profile namespace");
    return fakeProfilesDirectory;
  }
};
Object.defineProperty(globalThis, "navigator", {
  configurable: true,
  value: { storage: { async getDirectory() {
    return { async getDirectoryHandle(name) {
      assert.equal(name, "portedopenrails-packages", "reads must enter the package namespace");
      return fakePackagesDirectory;
    } };
  } } }
});
const { listEntryDescriptors } = await import("../src/OpenRails.Web/wwwroot/js/route-package-indexer.js");
const descriptors = await listEntryDescriptors(indexedArchiveId, indexedProfileId);
assert.deepEqual(descriptors, [
  { path: "route/terrain.dat", uncompressedSize: 4 },
  { path: "route/world.dat", uncompressedSize: 8192 }
]);

const indexerModule = await import("../src/OpenRails.Web/wwwroot/js/route-package-indexer.js");
const opened = await indexerModule.readEntryBytes(indexedArchiveId, "route/terrain.dat", indexedProfileId, 16);
assert.equal(new TextDecoder().decode(opened), "test",
  "readEntryBytes must read and validate the active profile's archive entry");
await assert.rejects(
  indexerModule.readEntryBytes(indexedArchiveId, "route/terrain.dat", indexedProfileId, 3),
  /exceeds the 3-byte read limit/,
  "metadata reads must enforce their maximum entry size before returning bytes");

const originalDotNet = globalThis.DotNet;
let streamReferenceValue;
globalThis.DotNet = {
  createJSStreamReference(value) {
    streamReferenceValue = value;
    return { value };
  }
};
const streamReference = await indexerModule.openEntry(indexedArchiveId, "route/terrain.dat", indexedProfileId);
assert.ok(streamReferenceValue instanceof Uint8Array,
  "openEntry must pass a native Uint8Array to Blazor's stream-reference bridge");
assert.equal(new TextDecoder().decode(streamReferenceValue), "test");
assert.equal(streamReference.value, streamReferenceValue);
if (originalDotNet === undefined) delete globalThis.DotNet;
else globalThis.DotNet = originalDotNet;
if (originalNavigator) Object.defineProperty(globalThis, "navigator", originalNavigator);
else delete globalThis.navigator;

console.log("Route package persisted-index validation tests passed.");
