import assert from "node:assert/strict";
import { mkdir } from "node:fs/promises";
import { chromium } from "playwright";

const screenshotDir = process.env.RENDERER_SCREENSHOT_DIR || "artifacts/renderer-screenshots";
await mkdir(screenshotDir, { recursive: true });

const browser = await chromium.launch({
  headless: true,
  args: ["--enable-webgl", "--use-gl=angle", "--use-angle=swiftshader", "--enable-unsafe-swiftshader"]
});
try {
  const page = await browser.newPage({ viewport: { width: 1280, height: 800 }, deviceScaleFactor: 1 });
  const pageErrors = [];
  const viewportScreenshot = `${screenshotDir}/webgl2-viewport.png`;
  const browserScreenshot = `${screenshotDir}/chromium-page.png`;
  const consoleErrors = [];
  page.on("pageerror", error => pageErrors.push(error.message));
  page.on("console", message => { if (message.type() === "error") consoleErrors.push(message.text()); });
  await page.goto("http://127.0.0.1:8765/", { waitUntil: "domcontentloaded" });
  try {
  const result = await page.evaluate(async () => {
    const canvas = document.createElement("canvas");
    canvas.width = 640;
    canvas.height = 480;
    canvas.style.width = "640px";
    canvas.style.height = "480px";
    document.body.append(canvas);
    const renderer = await import("/src/OpenRails.Web/wwwroot/js/route-terrain-renderer.js");
    renderer.initialize(canvas);
    const triangle = new Float32Array([
      -1, 0, -1, 0, 0, 1, 0, -1, 1, 0, 0, 0, 1, .5, 1
    ]);
    const indexes = new Uint32Array([0, 1, 2]);
    const texture = { width: 2, height: 2, pixels: new Uint8Array([
      255, 0, 0, 255, 0, 255, 0, 255,
      0, 0, 255, 255, 255, 255, 255, 255
    ]) };
    const terrain = { vertices: triangle, indices: indexes, textureIndex: 0 };
    const track = { vertices: new Float32Array([
      -1, .02, -1, 1, .02, -1, 0, .02, 1
    ]), indices: indexes };
    const scenery = { vertices: new Float32Array([
      -.5, .1, -.5, 0, 0, .5, .1, -.5, 1, 0, 0, .8, .5, .5, 1
    ]), indices: indexes, textureIndexes: [0, -1, -1, -1], textureCoordinateChannels: [],
      material: { textureBindings: [{ filterMode: 1 }] } };
    const rollingStock = { vertices: new Float32Array([
      -.3, .15, -.3, 0, 0, .3, .15, -.3, 1, 0, 0, .55, .3, .5, 1
    ]), indices: indexes, textureIndexes: [-1, -1, -1, -1], textureCoordinateChannels: [] };
    // Include one malformed batch to prove rejected input is visible in diagnostics.
    const malformed = { vertices: new Float32Array([0, 0, NaN, 0, 0]), indices: indexes };
    renderer.drawTerrainTextured([terrain, malformed], [texture], new Float32Array([
      -1, .01, -1, 1, .01, -1
    ]), track, [scenery], [texture], [rollingStock]);
    const diagnostics = renderer.getRendererDiagnostics();
    const gl = canvas.getContext("webgl2");
    // Regression: the first train frame must render even if terrain and scenery
    // have not streamed in yet. Previously this path returned before drawing.
    renderer.drawTerrainTextured([], [], new Float32Array(), null, [], [], [rollingStock]);
    const rollingStockOnlyPixels = new Uint8Array(canvas.width * canvas.height * 4);
    gl.readPixels(0, 0, canvas.width, canvas.height, gl.RGBA, gl.UNSIGNED_BYTE, rollingStockOnlyPixels);
    let rollingStockOnlyChangedPixels = 0;
    for (let i = 0; i < rollingStockOnlyPixels.length; i += 4) {
      if (rollingStockOnlyPixels[i] !== 18 || rollingStockOnlyPixels[i + 1] !== 23 ||
          rollingStockOnlyPixels[i + 2] !== 31) rollingStockOnlyChangedPixels++;
    }
    const error = gl ? gl.getError() : -1;
    renderer.cleanup?.();
    return { diagnostics, error, rollingStockOnlyChangedPixels,
      canvasWidth: canvas.width, canvasHeight: canvas.height };
  });
  // Save the actual rendered canvas before assertions so failed visual checks still leave evidence.
  await page.locator("canvas").last().screenshot({ path: viewportScreenshot });
  await page.screenshot({ path: browserScreenshot, fullPage: true });
  assert.equal(result.diagnostics.context, "WebGL2", "WebGL2 context must initialize");
  assert.ok(result.diagnostics.capabilities?.maxTextureSize > 0, "GPU capability limits must be reported");
  assert.ok(result.diagnostics.capabilities?.version?.includes("WebGL 2"), "WebGL version must be reported");
  assert.equal(result.diagnostics.terrainPatches, 1, "one valid terrain patch must reach the renderer");
  assert.equal(result.diagnostics.input.terrainSubmitted, 2, "submitted terrain count must be reported");
  assert.equal(result.diagnostics.input.terrainRejected, 1, "malformed terrain rejection must be reported");
  assert.equal(result.diagnostics.uploadedTerrainTextures, 1, "valid RGBA terrain texture must upload");
  assert.equal(result.diagnostics.trackMeshVertices, 3, "real indexed track mesh must reach the renderer");
  assert.equal(result.diagnostics.sceneryBatches, 1, "scenery batch must reach the renderer");
  assert.equal(result.diagnostics.sceneryTextures, 1, "valid scenery texture referenced by the batch must upload");
  assert.equal(result.diagnostics.rollingStockBatches, 1, "rolling-stock batch must reach the renderer");
  assert.equal(result.diagnostics.rollingStockVertices, 3, "rolling-stock vertex count must be reported");
  assert.ok(result.canvasWidth > 0 && result.canvasHeight > 0, "canvas backing store must be sized");
  assert.ok(result.rollingStockOnlyChangedPixels > 0,
    "rolling-stock-only first frame must draw geometry instead of leaving the clear color");
  assert.equal(result.diagnostics.lastGlError, "none", "renderer must not leave a WebGL error");
  assert.equal(result.error, 0, "WebGL must report NO_ERROR after diagnostics");
  assert.deepEqual(pageErrors, [], "renderer must not raise browser page errors");
  assert.deepEqual(consoleErrors, [], "renderer must not log browser console errors");
  console.log("Headless Chromium WebGL2 scene-pipeline smoke test passed.", JSON.stringify({
    viewportScreenshot, browserScreenshot,
    diagnostics: result.diagnostics, canvasWidth: result.canvasWidth, canvasHeight: result.canvasHeight,
    pageErrors, consoleErrors
  }));
  } catch (error) {
    // Preserve the browser state on failures too; this is the most useful artifact for black-screen triage.
    await page.screenshot({ path: browserScreenshot, fullPage: true }).catch(() => {});
    throw error;
  }
} finally {
  await browser.close();
}