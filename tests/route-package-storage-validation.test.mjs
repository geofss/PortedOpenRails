import assert from "node:assert/strict";
import { storeArchive } from "../src/OpenRails.Web/wwwroot/js/route-package-storage.js";

const originalNavigator = Object.getOwnPropertyDescriptor(globalThis, "navigator");
Object.defineProperty(globalThis, "navigator", {
  configurable: true,
  value: { storage: { async getDirectory() { throw new Error("Storage should not be accessed for invalid arguments."); } } }
});

const progress = { invokeMethodAsync() {} };
await assert.rejects(storeArchive({}, "route.zip", 0, 100, 0, progress), /size or storage limit is invalid/);
await assert.rejects(storeArchive({}, "route.zip", 10, 0, 0, progress), /size or storage limit is invalid/);
await assert.rejects(storeArchive({}, "route.zip", 10, 100, -1, progress), /size or storage limit is invalid/);
await assert.rejects(storeArchive({}, "route.zip", Number.MAX_SAFE_INTEGER, Number.MAX_SAFE_INTEGER, 1, progress), /size or storage limit is invalid/);
await assert.rejects(storeArchive({}, "route.zip", 10, 100, 0, null), /progress reporting is unavailable/);

// A failed final progress callback must roll back both the ZIP and its metadata.
const removedEntries = [];
const fakeDirectory = {
  async getFileHandle(name) {
    return {
      async createWritable() {
        return {
          async write() {},
          async close() {},
          async abort() {}
        };
      }
    };
  },
  async removeEntry(name) { removedEntries.push(name); }
};
const fakeRoot = {
  async getDirectoryHandle() { return fakeDirectory; }
};
Object.defineProperty(globalThis, "navigator", {
  configurable: true,
  value: {
    storage: {
      async estimate() { return { quota: 1_000_000, usage: 0 }; },
      async persist() { return true; },
      async getDirectory() { return fakeRoot; }
    }
  }
});
const uploadStream = new ReadableStream({
  start(controller) {
    controller.enqueue(new Uint8Array([1, 2, 3, 4]));
    controller.close();
  }
});
await assert.rejects(
  storeArchive({ async stream() { return uploadStream; } }, "route.zip", 4, 100, 0, {
    async invokeMethodAsync() { throw new Error("progress callback failed"); }
  }),
  /progress callback failed/
);
assert.equal(removedEntries.length, 2);
assert.ok(removedEntries.some(name => name.endsWith(".zip")));
assert.ok(removedEntries.some(name => name.endsWith(".json")));

if (originalNavigator) Object.defineProperty(globalThis, "navigator", originalNavigator);
else delete globalThis.navigator;

console.log("Route package storage validation tests passed.");
