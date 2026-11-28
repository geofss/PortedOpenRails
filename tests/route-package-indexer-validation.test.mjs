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

console.log("Route package persisted-index validation tests passed.");
