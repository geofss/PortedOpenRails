import assert from "node:assert/strict";
import { isValidRgbaTextureSource } from "../src/OpenRails.Web/wwwroot/js/route-terrain-renderer.js";

const rgba = (width, height) => ({
  width,
  height,
  pixels: new Uint8Array(width * height * 4)
});

assert.equal(isValidRgbaTextureSource(rgba(2, 2), 4096), true);
assert.equal(isValidRgbaTextureSource(rgba(2, 2), 1), false);
assert.equal(isValidRgbaTextureSource({ width: 0, height: 2, pixels: new Uint8Array(0) }), false);
assert.equal(isValidRgbaTextureSource({ width: -1, height: 2, pixels: new Uint8Array(0) }), false);
assert.equal(isValidRgbaTextureSource({ width: 2.5, height: 2, pixels: new Uint8Array(20) }), false);
assert.equal(isValidRgbaTextureSource({ width: 2, height: 2, pixels: new Uint8Array(15) }), false);
assert.equal(isValidRgbaTextureSource({ width: 2, height: 2, pixels: null }), false);
assert.equal(isValidRgbaTextureSource({ width: Number.MAX_SAFE_INTEGER, height: 4, pixels: [] }), false);
assert.equal(isValidRgbaTextureSource(rgba(1, 1), 0), false);

console.log("Route renderer texture validation tests passed.");
