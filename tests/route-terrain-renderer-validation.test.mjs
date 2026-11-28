import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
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
assert.equal(isValidRgbaTextureSource({ width: 1, height: 1, pixels: new Uint8ClampedArray(4) }), true);
assert.equal(isValidRgbaTextureSource({ width: 1, height: 1, pixels: new Int8Array(4) }), true);
assert.equal(isValidRgbaTextureSource({ width: 1, height: 1, pixels: new DataView(new ArrayBuffer(4)) }), false);
assert.equal(isValidRgbaTextureSource({ width: 1, height: 1, pixels: new Float32Array(1) }), false);
assert.equal(isValidRgbaTextureSource({ width: 1, height: 1, pixels: new ArrayBuffer(4) }), true);
const backing = new Uint8Array([99, 1, 2, 3, 4, 99]);
assert.equal(isValidRgbaTextureSource({ width: 1, height: 1, pixels: backing.subarray(1, 5) }), true);

const rendererSource = await readFile(new URL("../src/OpenRails.Web/wwwroot/js/route-terrain-renderer.js", import.meta.url), "utf8");
assert.match(rendererSource, /gl = program = terrainProgram = shapeProgram = canvasRef = null;/,
  "cleanup must clear every cached WebGL program before the renderer is initialized again");

console.log("Route renderer texture and lifecycle validation tests passed.");
