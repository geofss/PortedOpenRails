import assert from "node:assert/strict";
import { chromium } from "playwright";

const browser = await chromium.launch({
  headless: true,
  args: ["--enable-webgl", "--use-gl=angle", "--use-angle=swiftshader", "--enable-unsafe-swiftshader"]
});
try {
  const page = await browser.newPage({ viewport: { width: 1280, height: 800 }, deviceScaleFactor: 1 });
  const pageErrors = [];
  page.on("pageerror", error => pageErrors.push(error.message));
  await page.goto("http://127.0.0.1:8765/", { waitUntil: "domcontentloaded" });
  const result = await page.evaluate(async () => {
    const canvas = document.createElement("canvas");
    canvas.width = 640;
    canvas.height = 480;
    canvas.style.width = "640px";
    canvas.style.height = "480px";
    document.body.append(canvas);
    const renderer = await import("/src/OpenRails.Web/wwwroot/js/route-terrain-renderer.js");
    renderer.initialize(canvas);
    renderer.drawTerrainTextured([{
      vertices: new Float32Array([
        -1, 0, -1, 0, 0,
         1, 0, -1, 1, 0,
         0, 0,  1, .5, 1
      ]),
      indices: new Uint32Array([0, 1, 2]),
      textureIndex: -1
    }], [], new Float32Array([-1, .01, -1, 1, .01, -1]), null, [{
      vertices: new Float32Array([
        -0.5, 0.1, -0.5, 0, 0,
         0.5, 0.1, -0.5, 1, 0,
         0, 0.8, 0.5, 0.5, 1
      ]),
      indices: new Uint32Array([0, 1, 2]),
      textureIndexes: [-1, -1, -1, -1],
      textureCoordinateChannels: []
    }]);
    const diagnostics = renderer.getRendererDiagnostics();
    const gl = canvas.getContext("webgl2");
    const error = gl ? gl.getError() : -1;
    renderer.cleanup?.();
    return { diagnostics, error, canvasWidth: canvas.width, canvasHeight: canvas.height };
  });
  assert.equal(result.diagnostics.context, "WebGL2", "WebGL2 context must initialize");
  assert.equal(result.diagnostics.terrainPatches, 1, "one valid terrain patch must reach the renderer");
  assert.ok(result.canvasWidth > 0 && result.canvasHeight > 0, "canvas backing store must be sized");
  assert.equal(result.error, 0, "WebGL must report NO_ERROR after drawing");
  assert.deepEqual(pageErrors, [], "renderer must not raise browser page errors");
  console.log("Headless Chromium WebGL2 terrain renderer smoke test passed.", JSON.stringify(result));
} finally {
  await browser.close();
}
