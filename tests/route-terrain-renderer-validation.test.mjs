import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { isValidRgbaTextureSource, isValidIndexedGeometry, isValidLineGeometry, isValidWaterGeometry, isValidNormalBuffer, getCanvasBackingSize, sanitizeGeometryBatches, sanitizeTextureSources, getShapeMaterialRenderState } from "../src/OpenRails.Web/wwwroot/js/route-terrain-renderer.js";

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

const mipTexture = {
  width: 4,
  height: 4,
  pixels: new Uint8Array(4 * 4 * 4),
  mipLevels: [
    { width: 4, height: 4, pixels: new Uint8Array(4 * 4 * 4) },
    { width: 2, height: 2, pixels: new Uint8Array(2 * 2 * 4) },
    { width: 1, height: 1, pixels: new Uint8Array(4) }
  ]
};
assert.equal(isValidRgbaTextureSource(mipTexture), true);
assert.equal(isValidRgbaTextureSource({ width: 4, height: 4, mipLevels: mipTexture.mipLevels }), true,
  "a complete mip chain must be uploadable without a duplicate top-level base-pixel array");
assert.equal(isValidRgbaTextureSource({
  ...mipTexture,
  mipLevels: [...mipTexture.mipLevels.slice(0, 2), { width: 1, height: 1, pixels: new Uint8Array(3) }]
}), false);
assert.equal(isValidRgbaTextureSource({
  ...mipTexture,
  mipLevels: [mipTexture.mipLevels[0], { width: 1, height: 1, pixels: new Uint8Array(4) }]
}), false);
assert.equal(isValidRgbaTextureSource({
  ...mipTexture,
  mipLevels: [...mipTexture.mipLevels, { width: 1, height: 1, pixels: new Uint8Array(4) }]
}), false, "mip chains must stop at the first 1x1 level");
assert.equal(isValidRgbaTextureSource({
  width: 1,
  height: 4,
  pixels: new Uint8Array(16),
  mipLevels: [
    { width: 1, height: 4, pixels: new Uint8Array(16) },
    { width: 1, height: 2, pixels: new Uint8Array(8) },
    { width: 1, height: 1, pixels: new Uint8Array(4) }
  ]
}), true, "non-square textures must retain their complete valid mip chain");


// Triangle geometry is validated before upload: malformed route chunks are
// isolated instead of generating WebGL errors or aborting the complete frame.
const validVertices = new Float32Array([
  0, 0, 0, 0, 0,
  1, 0, 0, 1, 0,
  0, 0, 1, 0, 1
]);
assert.equal(isValidIndexedGeometry(validVertices, new Uint32Array([0, 1, 2]), 5), true);
assert.equal(isValidIndexedGeometry(validVertices, new Uint32Array([0, 1, 3]), 5), false);
assert.equal(isValidIndexedGeometry(validVertices, new Uint32Array([0, 1]), 5), false);
assert.equal(isValidIndexedGeometry(new Float32Array([0, 0, NaN, 0, 0]), [0, 0, 0], 5), false);
assert.equal(isValidIndexedGeometry(new Float32Array([0, 0, 0, 0]), [0, 0, 0], 5), false);
assert.equal(isValidIndexedGeometry([0, 0, 0, 0, 0, 1, 0, 0, 1, 0, 0, 0, 1, 0, 1], [0, 1, 2], 5), true);
assert.equal(isValidLineGeometry(new Float32Array([0, 0, 0, 1, 1, 1])), true);
assert.equal(isValidLineGeometry(new Float32Array([0, 0, Infinity])), false);
assert.equal(isValidLineGeometry(new Float32Array([0, 0])), false);
assert.equal(isValidWaterGeometry(new Float32Array([0, 1, 0, 1, 1, 0, 0, 1, 1]), [0, 1, 2]), true);
assert.equal(isValidWaterGeometry([0, 1, 0, 1, NaN, 0, 0, 1, 1], [0, 1, 2]), false);
assert.equal(isValidWaterGeometry([0, 1, 0, 1, 1, 0, 0, 1, 1], [0, 1, 3]), false);
assert.equal(isValidWaterGeometry([], []), false);
assert.equal(isValidNormalBuffer(new Float32Array([0, 1, 0, 0, 1, 0]), 2), true);
assert.equal(isValidNormalBuffer([0, 1, 0, NaN, 1, 0], 2), false);
assert.equal(isValidNormalBuffer([0, 1, 0], 2), false);

// High-DPI displays are constrained by the device's renderbuffer/viewport
// dimensions and a fixed backing-store pixel budget.
assert.deepEqual(getCanvasBackingSize(1920, 1080, 1, 1), { width: 1920, height: 1080 });
assert.deepEqual(getCanvasBackingSize(100, 50, 2, 0.5), { width: 100, height: 50 });
const boundedCanvas = getCanvasBackingSize(7680, 4320, 2, 1, 8192, 8_000_000);
assert.ok(boundedCanvas.width <= 8192 && boundedCanvas.height <= 8192);
assert.ok(boundedCanvas.width * boundedCanvas.height <= 8_000_000);
assert.deepEqual(getCanvasBackingSize(0, 100), { width: 1, height: 1 });

const rendererSource = await readFile(new URL("../src/OpenRails.Web/wwwroot/js/route-terrain-renderer.js", import.meta.url), "utf8");
assert.match(rendererSource, /gl = program = terrainProgram = waterProgram = shapeProgram = canvasRef = null;/,
  "cleanup must clear every cached WebGL program before the renderer is initialized again");
assert.match(rendererSource, /trackLinePoints: \(storedTerrainLines\?\.length \?\? 0\) \/ 3,[\s\S]*?trackMeshVertices: \(storedTrackMesh\?\.vertices\?\.length \?\? 0\) \/ 3,/ , "empty geometry diagnostics must report zero rather than JSON null");
assert.match(rendererSource, /vNormal=normal/ , "terrain shader must receive native vertex normals");
assert.match(rendererSource, /dFdx\(vWorldPosition\)/, "textured diffuse materials must derive face lighting from world-space geometry");
assert.match(rendererSource, /const attributeNames=\["position","uv0","uv1","uv2","uv3","worldPosition"\]/, "worldPosition must be bound as the sixth vertex attribute; otherwise diffuse lighting receives an unbound zero vector and track/train meshes can render black or disappear");
assert.match(rendererSource, /uniform bool diffuseLighting/, "native TexDiff shader modes must enable diffuse lighting");
assert.match(rendererSource, /waterPatches = all\.filter/ , "water meshes must be isolated and validated before rendering");
const terrainDrawStart = rendererSource.indexOf("export function drawTerrainTextured");
const allPatchesDeclaration = rendererSource.indexOf("const all = patches;", terrainDrawStart);
const waterFilterDeclaration = rendererSource.indexOf("const waterPatches = all.filter", terrainDrawStart);
assert.ok(allPatchesDeclaration >= terrainDrawStart && allPatchesDeclaration < waterFilterDeclaration,
  "the scene collection must be initialized before validating water patches");
assert.match(rendererSource, /export function updateAnimatedSceneGeometry/,
  "animated scenery and rolling stock must be updateable without rebuilding terrain geometry");
assert.match(rendererSource, /terrainProgram = waterProgram = shapeProgram = null;/,
  "context restoration must recreate the water shader with the other WebGL programs");
assert.match(rendererSource, /outColor=vec4\(0\.12,0\.48,0\.66,0\.58\)/,
  "native water patches must use a translucent water surface");

console.log("Route renderer texture and lifecycle validation tests passed.");

const validBatch = { vertices: validVertices, indices: new Uint32Array([0, 1, 2]) };
const invalidBatch = { vertices: validVertices, indices: new Uint32Array([0, 1, 9]) };
assert.deepEqual(sanitizeGeometryBatches([validBatch, invalidBatch, null]), [validBatch]);
assert.deepEqual(sanitizeGeometryBatches({ not: "an array" }), []);
const validTexture = rgba(1, 1);
const invalidTexture = { width: 2, height: 2, pixels: new Uint8Array(3) };
const normalizedTextures = sanitizeTextureSources([validTexture, invalidTexture]);
assert.equal(normalizedTextures.length, 2, "texture slot indexes must remain stable");
assert.equal(normalizedTextures[0], validTexture);
assert.equal(normalizedTextures[1], null);
assert.deepEqual(sanitizeTextureSources(null), []);

assert.deepEqual(getShapeMaterialRenderState({ shaderName: "Tex" }, {}), {
  blendMode: "opaque", diffuse: false, alphaTest: false, zWrite: true, lightingModel: ""
});
assert.deepEqual(getShapeMaterialRenderState({ ShaderName: "BlendATexDiff", ZBufferMode: 0 }, { alphaTest: true }), {
  blendMode: "alpha", diffuse: true, alphaTest: true, zWrite: false, lightingModel: ""
});
assert.deepEqual(getShapeMaterialRenderState({ shaderName: "AddATexDiff", zBufferMode: 1 }, {}), {
  blendMode: "additive", diffuse: true, alphaTest: false, zWrite: true, lightingModel: ""
});
assert.equal(getShapeMaterialRenderState({ shaderName: "TexDiff", lightModelName: "OptFullBright" }).lightingModel, "optfullbright");

