let gl, program, canvasRef, storedVertices, storedIndices, storedTrackLines;
let rotation = 0, pitch = 0.72, zoom = 1, dragging = false, lastX = 0, lastY = 0;
let wheelHandler, pointerDownHandler, pointerMoveHandler, pointerUpHandler, resizeHandler, resizeObserver, contextLostHandler, contextRestoredHandler;
const activePointers = new Map();
let renderScale = 1;
let cameraChangeCallback = null, cameraNotifyFrame = 0, cameraNotifyTimer = null;
let lastSceneCameraPosition = null, lastNotifiedCameraPosition = null;
let lastSceneSpan = 1, lastCameraNotifyAt = 0;
let cameraFocus = null;
const qualityStorageKey = "ported-openrails-preview-quality";

const supportedQualityPresets = new Set(["low", "medium", "high"]);

// Convert byte-oriented pixel storage without changing typed-array element values.
// In particular, new Uint8Array(Float32Array) performs numeric conversion rather than
// viewing the original bytes, which silently corrupts decoded texture data.
function getRgbaPixelBytes(pixels) {
  if (pixels instanceof ArrayBuffer) return new Uint8Array(pixels);
  if (!ArrayBuffer.isView(pixels) || pixels instanceof DataView ||
      pixels.BYTES_PER_ELEMENT !== 1) return null;
  try {
    return new Uint8Array(pixels.buffer, pixels.byteOffset, pixels.byteLength);
  } catch {
    // A detached or otherwise invalid backing buffer is not uploadable.
    return null;
  }
}

// Reject malformed or device-incompatible decoded images before they reach WebGL.
// Returning null from the uploader preserves texture indices while allowing the
// renderer to fall back to the source material's untextured appearance.
export function isValidRgbaTextureSource(source, maximumTextureSize = 16384) {
  const width = source?.width;
  const height = source?.height;
  if (!Number.isSafeInteger(width) || width <= 0 ||
      !Number.isSafeInteger(height) || height <= 0 ||
      !Number.isSafeInteger(maximumTextureSize) || maximumTextureSize <= 0 ||
      width > maximumTextureSize || height > maximumTextureSize) return false;

  const levels = Array.isArray(source.mipLevels) && source.mipLevels.length > 0
    ? source.mipLevels
    : [{ width, height, pixels: source.pixels }];
  // WebGL mip levels stop at 1x1. Repeated terminal levels are invalid and
  // can make texImage2D fail after earlier levels have already been uploaded.
  const maximumMipLevels = 1 + Math.floor(Math.log2(Math.max(width, height)));
  if (levels.length > maximumMipLevels) return false;
  let levelWidth = width;
  let levelHeight = height;
  for (const level of levels) {
    const pixels = getRgbaPixelBytes(level?.pixels);
    if (level?.width !== levelWidth || level?.height !== levelHeight ||
        !Number.isSafeInteger(levelWidth * levelHeight * 4) ||
        pixels?.byteLength !== levelWidth * levelHeight * 4) return false;
    levelWidth = Math.max(1, levelWidth >> 1);
    levelHeight = Math.max(1, levelHeight >> 1);
  }
  return true;
}

// Cache GPU index-format conversions against source index arrays. Scene redraws
// (camera orbit/zoom and train motion) reuse the route's indices rather than
// allocating and converting a new Uint32Array for every patch/batch each frame.
const indexBufferCache = new WeakMap();
let gpuIndexBufferCache = new Map();
const gpuIndexBuffers = new Set();
let gpuVertexBufferCache = new Map();
const gpuVertexBuffers = new Set();
function getCachedGpuVertexBuffer(owner, buildPacked) {
  if (!gl || !owner || (typeof owner !== "object" && typeof owner !== "function")) return null;
  let buffer = gpuVertexBufferCache.get(owner);
  if (buffer) {
    gpuVertexBufferCache.delete(owner);
    gpuVertexBufferCache.set(owner, buffer);
    return buffer;
  }
  const packed = buildPacked();
  buffer = gl.createBuffer();
  if (!buffer) return null;
  gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
  gl.bufferData(gl.ARRAY_BUFFER, packed, gl.STATIC_DRAW);
  gpuVertexBufferCache.set(owner, buffer);
  gpuVertexBuffers.add(buffer);
  // Streamed routes can visit thousands of terrain tiles. Bound GPU residency.
  while (gpuVertexBufferCache.size > 256) {
    const oldest = gpuVertexBufferCache.entries().next().value;
    if (!oldest) break;
    gpuVertexBufferCache.delete(oldest[0]);
    gl.deleteBuffer(oldest[1]);
    gpuVertexBuffers.delete(oldest[1]);
  }
  return buffer;
}
function releaseCachedGpuVertexBuffers() {
  if (gl) for (const buffer of gpuVertexBuffers) gl.deleteBuffer(buffer);
  gpuVertexBuffers.clear();
  gpuVertexBufferCache = new Map();
}
function getCachedGpuIndexBuffer(indices) {
  if (!gl || !indices || (typeof indices !== "object" && typeof indices !== "function")) return null;
  let buffer = gpuIndexBufferCache.get(indices);
  if (buffer) {
    gpuIndexBufferCache.delete(indices);
    gpuIndexBufferCache.set(indices, buffer);
    return buffer;
  }
  buffer = gl.createBuffer();
  if (!buffer) return null;
  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, buffer);
  gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, getCachedIndexBuffer(indices), gl.STATIC_DRAW);
  gpuIndexBufferCache.set(indices, buffer);
  gpuIndexBuffers.add(buffer);
  // Index buffers are route-owned too. A WeakMap alone did not bound GPU
  // residency because gpuIndexBuffers held every WebGLBuffer strongly until
  // renderer disposal. Keep a camera-working-set-sized LRU instead.
  while (gpuIndexBufferCache.size > 256) {
    const oldest = gpuIndexBufferCache.entries().next().value;
    if (!oldest) break;
    gpuIndexBufferCache.delete(oldest[0]);
    gl.deleteBuffer(oldest[1]);
    gpuIndexBuffers.delete(oldest[1]);
  }
  return buffer;
}
function releaseCachedGpuIndexBuffers() {
  if (gl) for (const buffer of gpuIndexBuffers) gl.deleteBuffer(buffer);
  gpuIndexBuffers.clear();
  gpuIndexBufferCache = new Map();
  releaseCachedGpuVertexBuffers();
}
function getCachedIndexBuffer(indices) {
  if (!indices || (typeof indices !== "object" && typeof indices !== "function")) return null;
  let cached = indexBufferCache.get(indices);
  if (!cached) {
    cached = indices instanceof Uint32Array ? indices : new Uint32Array(indices);
    indexBufferCache.set(indices, cached);
  }
  return cached;
}

function isNumericBuffer(value) {
  return Array.isArray(value) || (ArrayBuffer.isView(value) && !(value instanceof DataView));
}

// Validate untrusted route geometry once, at scene-update time, rather than
// allowing malformed buffers or out-of-range indices to reach WebGL draw calls.
export function isValidIndexedGeometry(vertices, indices, vertexStride = 5) {
  if (!isNumericBuffer(vertices) || !isNumericBuffer(indices) ||
      !Number.isSafeInteger(vertexStride) || vertexStride < 3 ||
      vertices.length === 0 || vertices.length % vertexStride !== 0 ||
      indices.length === 0 || indices.length % 3 !== 0) return false;
  const vertexCount = vertices.length / vertexStride;
  for (let i = 0; i < vertices.length; i++) {
    if (!Number.isFinite(vertices[i])) return false;
  }
  for (let i = 0; i < indices.length; i++) {
    const index = indices[i];
    if (!Number.isSafeInteger(index) || index < 0 || index >= vertexCount) return false;
  }
  return true;
}

export function isValidNormalBuffer(normals, vertexCount) {
  if (!isNumericBuffer(normals) || !Number.isSafeInteger(vertexCount) || vertexCount <= 0 ||
      normals.length !== vertexCount * 3) return false;
  for (let i = 0; i < normals.length; i++) {
    if (!Number.isFinite(normals[i])) return false;
  }
  return true;
}

export function isValidWaterGeometry(vertices, indices) {
  if (!isNumericBuffer(vertices) || vertices.length === 0 || vertices.length % 3 !== 0 ||
      !isNumericBuffer(indices) || indices.length === 0 || indices.length % 3 !== 0) return false;
  for (let i = 0; i < vertices.length; i++) {
    if (!Number.isFinite(vertices[i])) return false;
  }
  const vertexCount = vertices.length / 3;
  for (let i = 0; i < indices.length; i++) {
    if (!Number.isSafeInteger(indices[i]) || indices[i] < 0 || indices[i] >= vertexCount) return false;
  }
  return true;
}

export function isValidLineGeometry(vertices) {
  if (!isNumericBuffer(vertices) || vertices.length % 3 !== 0) return false;
  for (let i = 0; i < vertices.length; i++) {
    if (!Number.isFinite(vertices[i])) return false;
  }
  return true;
}

// Normalize asset collections at the browser/GPU boundary. Texture slots retain
// their original indices: an invalid image becomes a null upload, not a shifted
// material reference that could bind the wrong ACE texture.
export function sanitizeGeometryBatches(batches, vertexStride = 5) {
  if (!Array.isArray(batches)) return [];
  return batches.filter(batch =>
    isValidIndexedGeometry(batch?.vertices, batch?.indices, vertexStride));
}

export function sanitizeTextureSources(sources) {
  if (!Array.isArray(sources)) return [];
  return sources.map(source =>
    isValidRgbaTextureSource(source, Number.MAX_SAFE_INTEGER) ? source : null);
}

function uploadRgbaTexture(source) {
  const maximumTextureSize = gl.getParameter(gl.MAX_TEXTURE_SIZE);
  if (!isValidRgbaTextureSource(source, maximumTextureSize)) return null;
  const texture = gl.createTexture();
  if (!texture) return null;
  try {
    // The base mip is already present as mipLevels[0]. Accept that canonical
    // representation so .NET-to-JS marshalling does not require a second full
    // copy of every decoded texture's base level.
    const pixels = getRgbaPixelBytes(source.pixels ?? source.mipLevels?.[0]?.pixels);
    if (!pixels) {
      gl.deleteTexture(texture);
      return null;
    }
    gl.bindTexture(gl.TEXTURE_2D, texture);
    gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, true);
    const levels = Array.isArray(source.mipLevels) && source.mipLevels.length > 0
      ? source.mipLevels
      : [{ width: source.width, height: source.height, pixels: source.pixels }];
    for (let level = 0; level < levels.length; level++) {
      const mip = levels[level];
      const mipPixels = getRgbaPixelBytes(mip.pixels);
      gl.texImage2D(gl.TEXTURE_2D, level, gl.RGBA, mip.width, mip.height, 0,
        gl.RGBA, gl.UNSIGNED_BYTE, mipPixels);
      if (gl.getError() !== gl.NO_ERROR) {
        gl.deleteTexture(texture);
        return null;
      }
    }
    const completeMipChain = levels.length ===
      1 + Math.floor(Math.log2(Math.max(source.width, source.height)));
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER,
      completeMipChain && levels.length > 1 ? gl.LINEAR_MIPMAP_LINEAR : gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.REPEAT);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.REPEAT);
    return texture;
  } catch {
    gl.deleteTexture(texture);
    return null;
  }
}

export function getSavedQualityPreset() {
  try {
    const value = globalThis.localStorage?.getItem(qualityStorageKey);
    return supportedQualityPresets.has(value) ? value : "high";
  } catch {
    return "high";
  }
}

export function saveQualityPreset(value) {
  if (!supportedQualityPresets.has(value)) return false;
  try {
    const storage = globalThis.localStorage;
    if (!storage) return false;
    storage.setItem(qualityStorageKey, value);
    return true;
  } catch {
    return false;
  }
}

let pinchStartDistance = 0, pinchStartZoom = 1;
const cameraPresets = {
  overview: { rotation: 0, pitch: 0.88, zoom: 1.45 },
  trackside: { rotation: 0.35, pitch: 0.58, zoom: 2.35 },
  topdown: { rotation: 0, pitch: 1.42, zoom: 0.9 }
};
const cameraStorageKey = "ported-openrails-camera-preset";
export function getSavedCameraPreset() {
  try {
    const value = globalThis.localStorage?.getItem(cameraStorageKey);
    return Object.hasOwn(cameraPresets, value) && value !== "overview" ? value : "trackside";
  } catch {
    return "trackside";
  }
}
export function saveCameraPreset(name) {
  if (!Object.hasOwn(cameraPresets, name)) return false;
  try {
    const storage = globalThis.localStorage;
    if (!storage) return false;
    storage.setItem(cameraStorageKey, name);
    return true;
  } catch {
    return false;
  }
}
let activeCameraPreset = "trackside";
export function setCameraPreset(name) {
  const preset = cameraPresets[name];
  if (!preset) return false;
  rotation = preset.rotation;
  pitch = preset.pitch;
  zoom = preset.zoom;
  activeCameraPreset = name;
  if (gl) redraw();
  return true;
}
export function getCameraPreset() { return activeCameraPreset; }

// Keep the active consist in frame while the route streams around it.
export function setCameraFocus(x, y, z) {
  if ([x, y, z].every(Number.isFinite)) cameraFocus = [x, y, z];
  else cameraFocus = null;
  if (gl && storedTerrainPatches) redraw();
  return cameraFocus !== null;
}

// Expose compact, in-page renderer health information for debugging on devices
// where developer tools are unavailable. This is intentionally read-only.
let lastSceneInputDiagnostics = {
  terrainSubmitted: 0, terrainAccepted: 0, terrainRejected: 0,
  shapeSubmitted: 0, shapeAccepted: 0, shapeRejected: 0,
  rollingStockSubmitted: 0, rollingStockAccepted: 0, rollingStockRejected: 0,
  textureSourcesSubmitted: 0, textureSourcesValid: 0, textureSourcesRejected: 0
};
export function getRendererDiagnostics() {
  const glError = gl ? gl.getError() : null;
  const debug = gl?.getExtension("WEBGL_debug_renderer_info");
  return {
    context: gl ? "WebGL2" : "unavailable",
    canvas: canvasRef ? { width: canvasRef.width, height: canvasRef.height,
      cssWidth: canvasRef.clientWidth, cssHeight: canvasRef.clientHeight } : null,
    capabilities: gl ? {
      maxTextureSize: gl.getParameter(gl.MAX_TEXTURE_SIZE),
      maxRenderbufferSize: gl.getParameter(gl.MAX_RENDERBUFFER_SIZE),
      maxViewportDimensions: Array.from(gl.getParameter(gl.MAX_VIEWPORT_DIMS)),
      vendor: debug ? gl.getParameter(debug.UNMASKED_VENDOR_WEBGL) : gl.getParameter(gl.VENDOR),
      renderer: debug ? gl.getParameter(debug.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER),
      version: gl.getParameter(gl.VERSION),
      shadingLanguageVersion: gl.getParameter(gl.SHADING_LANGUAGE_VERSION)
    } : null,
    input: { ...lastSceneInputDiagnostics },
    terrainPatches: storedTerrainPatches?.length ?? 0,
    terrainVertices: storedTerrainPatches?.reduce((sum, patch) => sum + patch.vertices.length / 5, 0) ?? 0,
    terrainIndices: storedTerrainPatches?.reduce((sum, patch) => sum + patch.indices.length, 0) ?? 0,
    terrainTextures: storedTerrainPixels?.length ?? 0,
    uploadedTerrainTextures: terrainTextures.filter(Boolean).length,
    trackLinePoints: (storedTerrainLines?.length ?? 0) / 3,
    trackMeshVertices: (storedTrackMesh?.vertices?.length ?? 0) / 3,
    trackMeshIndices: storedTrackMesh?.indices?.length ?? 0,
    sceneryBatches: storedShapeBatches?.length ?? 0,
    sceneryVertices: storedShapeBatches?.reduce((sum, batch) => sum + batch.vertices.length / 5, 0) ?? 0,
    sceneryTextures: shapeTextures.filter(Boolean).length,
    rollingStockBatches: storedRollingStockBatches?.length ?? 0,
    rollingStockVertices: storedRollingStockBatches?.reduce((sum, batch) => sum + batch.vertices.length / 5, 0) ?? 0,
    rollingStockIndices: storedRollingStockBatches?.reduce((sum, batch) => sum + batch.indices.length, 0) ?? 0,
    lastGlError: glError === null ? "not available" : glError === gl.NO_ERROR ? "none" : `0x${glError.toString(16)}`
  };
}

export function getCameraWorldPosition() {
  return lastSceneCameraPosition ? [...lastSceneCameraPosition] : null;
}

export function setCameraChangeCallback(callback) {
  cameraChangeCallback = callback || null;
  notifyCameraChanged();
}

function notifyCameraChanged() {
  if (!cameraChangeCallback || !lastSceneCameraPosition || cameraNotifyFrame) return;
  cameraNotifyFrame = requestAnimationFrame(() => {
    cameraNotifyFrame = 0;
    if (!cameraChangeCallback || !lastSceneCameraPosition) return;
    const next = lastSceneCameraPosition;
    if (lastNotifiedCameraPosition) {
      const dx = next[0] - lastNotifiedCameraPosition[0];
      const dy = next[1] - lastNotifiedCameraPosition[1];
      const dz = next[2] - lastNotifiedCameraPosition[2];
      const movement = Math.hypot(dx, dy, dz);
      if (movement < Math.max(8, lastSceneSpan * 0.002)) return;
      const now = performance.now();
      const remaining = 250 - (now - lastCameraNotifyAt);
      if (remaining > 0) {
        if (cameraNotifyTimer) clearTimeout(cameraNotifyTimer);
        cameraNotifyTimer = setTimeout(() => {
          cameraNotifyTimer = null;
          notifyCameraChanged();
        }, remaining);
        return;
      }
      lastCameraNotifyAt = now;
    }
    lastNotifiedCameraPosition = [...next];
    cameraChangeCallback.invokeMethodAsync("OnCameraChanged", next[0], next[1], next[2]).catch(() => {});
  });
}


export function initialize(canvas) {
  canvasRef = canvas;
  resizeCanvas();
  wheelHandler = e => { e.preventDefault(); zoom = Math.max(0.35, Math.min(5, zoom * (e.deltaY < 0 ? 1.12 : 0.89))); activeCameraPreset = "custom"; redraw(); };
  pointerDownHandler = e => {
    activePointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
    canvas.setPointerCapture(e.pointerId);
    if (activePointers.size >= 2) {
      const points = [...activePointers.values()];
      pinchStartDistance = pointerDistance(points[0], points[1]);
      pinchStartZoom = zoom;
      dragging = false;
    } else {
      dragging = true;
      lastX = e.clientX; lastY = e.clientY;
    }
  };
  pointerMoveHandler = e => {
    if (!activePointers.has(e.pointerId)) return;
    activePointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
    if (activePointers.size >= 2) {
      const points = [...activePointers.values()];
      const distance = pointerDistance(points[0], points[1]);
      if (pinchStartDistance > 0) {
        zoom = Math.max(0.35, Math.min(5, pinchStartZoom * distance / pinchStartDistance));
        activeCameraPreset = "custom";
        redraw();
      }
    } else if (dragging) {
      rotation += (e.clientX-lastX)*0.008;
      pitch = Math.max(0.15, Math.min(1.45, pitch+(e.clientY-lastY)*0.006));
      activeCameraPreset = "custom";
      lastX=e.clientX; lastY=e.clientY; redraw();
    }
  };
  pointerUpHandler = e => {
    activePointers.delete(e.pointerId);
    pinchStartDistance = 0;
    if (activePointers.size === 1) {
      const remaining = [...activePointers.values()][0];
      lastX = remaining.x; lastY = remaining.y; dragging = true;
    } else dragging = false;
  };
  resizeHandler = () => redraw();
  canvas.addEventListener('wheel', wheelHandler, { passive:false });
  canvas.addEventListener('pointerdown', pointerDownHandler);
  canvas.addEventListener('pointermove', pointerMoveHandler);
  canvas.addEventListener('pointerup', pointerUpHandler);
  canvas.addEventListener('pointercancel', pointerUpHandler);
  window.addEventListener('resize', resizeHandler);
  if (typeof ResizeObserver !== 'undefined') { resizeObserver = new ResizeObserver(resizeHandler); resizeObserver.observe(canvas); }
  gl = canvas.getContext("webgl2", { antialias: true, alpha: false });
  if (!gl) throw new Error("WebGL2 is not supported by this browser.");
  createBaseProgram();
  contextLostHandler = event => {
    event.preventDefault();
    releaseCachedGpuIndexBuffers();
    gl = null;
    program = terrainProgram = waterProgram = shapeProgram = null;
    terrainTextures = [];
    shapeTextures = [];
    uploadedTerrainPixels = uploadedShapePixels = null;
  };
  contextRestoredHandler = () => {
    gl = canvas.getContext("webgl2", { antialias: true, alpha: false });
    if (!gl) return;
    gpuIndexBufferCache = new WeakMap();
    gpuIndexBuffers.clear();
    createBaseProgram();
    terrainProgram = waterProgram = shapeProgram = null;
    terrainTextures = [];
    shapeTextures = [];
    uploadedTerrainPixels = uploadedShapePixels = null;
    redraw();
  };
  canvas.addEventListener("webglcontextlost", contextLostHandler, false);
  canvas.addEventListener("webglcontextrestored", contextRestoredHandler, false);
}
export function cleanup() {
  if (canvasRef) {
    canvasRef.removeEventListener('wheel', wheelHandler);
    canvasRef.removeEventListener('pointerdown', pointerDownHandler);
    canvasRef.removeEventListener('pointermove', pointerMoveHandler);
    canvasRef.removeEventListener('pointerup', pointerUpHandler);
    canvasRef.removeEventListener('pointercancel', pointerUpHandler);
  }
  if (resizeHandler) window.removeEventListener('resize', resizeHandler);
  if (canvasRef && contextLostHandler) canvasRef.removeEventListener('webglcontextlost', contextLostHandler);
  if (canvasRef && contextRestoredHandler) canvasRef.removeEventListener('webglcontextrestored', contextRestoredHandler);
  if (resizeObserver) resizeObserver.disconnect();
  if (gl) {
    releaseCachedGpuIndexBuffers();
    for (const texture of terrainTextures) gl.deleteTexture(texture);
    for (const texture of shapeTextures) gl.deleteTexture(texture);
    if (program) gl.deleteProgram(program);
    if (terrainProgram) gl.deleteProgram(terrainProgram);
    if (waterProgram) gl.deleteProgram(waterProgram);
    if (shapeProgram) gl.deleteProgram(shapeProgram);
  }
  gl = program = terrainProgram = waterProgram = shapeProgram = canvasRef = null;
  terrainTextures = []; shapeTextures = [];
  uploadedTerrainPixels = storedTerrainPatches = storedTerrainPixels = storedTerrainLines = storedTrackMesh = storedShapeBatches = storedShapePixels = uploadedShapePixels = null;
  storedRollingStockBatches = [];
  storedVertices = storedIndices = storedTrackLines = null;
  wheelHandler = pointerDownHandler = pointerMoveHandler = pointerUpHandler = resizeHandler = resizeObserver = contextLostHandler = contextRestoredHandler = null;
  activePointers.clear(); pinchStartDistance = 0;
  if (cameraNotifyFrame) cancelAnimationFrame(cameraNotifyFrame);
  if (cameraNotifyTimer) clearTimeout(cameraNotifyTimer);
  cameraNotifyFrame = 0; cameraNotifyTimer = null; cameraChangeCallback = null;
  lastSceneCameraPosition = lastNotifiedCameraPosition = null;
  lastSceneSpan = 1; lastCameraNotifyAt = 0;
  rotation = 0; pitch = 0.72; zoom = 1; activeCameraPreset = "overview"; dragging = false;
  renderScale = 1;
}
function createBaseProgram(){
  program = createLinkedProgram(`#version 300 es
    in vec3 position;
    in vec3 color;
    out vec3 vColor;
    void main(){ gl_Position=vec4(position,1.0); vColor=color; }`,
  `#version 300 es
    precision highp float;
    in vec3 vColor;
    out vec4 outColor;
    void main(){ outColor=vec4(vColor,1.0); }`);
  gl.enable(gl.DEPTH_TEST);
}
function pointerDistance(a,b){const dx=a.x-b.x,dy=a.y-b.y;return Math.hypot(dx,dy);}
function compile(type,source){
  const shader=gl.createShader(type);
  if(!shader) throw new Error("WebGL could not allocate a shader.");
  gl.shaderSource(shader,source);
  gl.compileShader(shader);
  if(!gl.getShaderParameter(shader,gl.COMPILE_STATUS)){
    const message=gl.getShaderInfoLog(shader)||"Unknown shader compilation error.";
    gl.deleteShader(shader);
    throw new Error(message);
  }
  return shader;
}
function createLinkedProgram(vertexSource,fragmentSource){
  let vertexShader=null,fragmentShader=null,linkedProgram=null;
  try{
    vertexShader=compile(gl.VERTEX_SHADER,vertexSource);
    fragmentShader=compile(gl.FRAGMENT_SHADER,fragmentSource);
    linkedProgram=gl.createProgram();
    if(!linkedProgram) throw new Error("WebGL could not allocate a shader program.");
    gl.attachShader(linkedProgram,vertexShader);
    gl.attachShader(linkedProgram,fragmentShader);
    gl.linkProgram(linkedProgram);
    if(!gl.getProgramParameter(linkedProgram,gl.LINK_STATUS))
      throw new Error(gl.getProgramInfoLog(linkedProgram)||"Unknown shader link error.");
    return linkedProgram;
  }catch(error){
    if(linkedProgram) gl.deleteProgram(linkedProgram);
    throw error;
  }finally{
    if(vertexShader) gl.deleteShader(vertexShader);
    if(fragmentShader) gl.deleteShader(fragmentShader);
  }
}

export function setRenderScale(scale){ renderScale=Math.max(0.5,Math.min(1,Number(scale)||1)); if(canvasRef) redraw(); }
export function refreshViewport(){
  return new Promise(resolve => {
    requestAnimationFrame(() => {
      if (canvasRef && gl) {
        resizeCanvas();
        redraw();
      }
      resolve(getRendererDiagnostics());
    });
  });
}
export function drawTerrain(vertices, indices, trackLines = []) {
  storedVertices=vertices; storedIndices=indices; storedTrackLines=trackLines; redraw();
}
export function getCanvasBackingSize(cssWidth,cssHeight,devicePixelRatio=1,scale=1,
  maximumDimension=16384,maximumPixels=16*1024*1024){
  if(!Number.isFinite(cssWidth)||!Number.isFinite(cssHeight)||cssWidth<=0||cssHeight<=0||
      !Number.isFinite(devicePixelRatio)||devicePixelRatio<=0||
      !Number.isFinite(scale)||scale<=0||
      !Number.isSafeInteger(maximumDimension)||maximumDimension<1||
      !Number.isSafeInteger(maximumPixels)||maximumPixels<1)
    return {width:1,height:1};
  const ratio=devicePixelRatio*scale;
  let width=Math.max(1,Math.min(maximumDimension,Math.floor(cssWidth*ratio)));
  let height=Math.max(1,Math.min(maximumDimension,Math.floor(cssHeight*ratio)));
  const pixels=width*height;
  if(pixels>maximumPixels){
    const reduction=Math.sqrt(maximumPixels/pixels);
    width=Math.max(1,Math.floor(width*reduction));
    height=Math.max(1,Math.floor(height*reduction));
  }
  return {width,height};
}
function resizeCanvas(){
  if(!canvasRef) return;
  let maximumDimension=16384;
  if(gl){
    const renderbufferLimit=gl.getParameter(gl.MAX_RENDERBUFFER_SIZE)||maximumDimension;
    const viewportLimits=gl.getParameter(gl.MAX_VIEWPORT_DIMS);
    maximumDimension=Math.max(1,Math.min(renderbufferLimit,
      viewportLimits?.[0]||maximumDimension,viewportLimits?.[1]||maximumDimension));
  }
  const size=getCanvasBackingSize(canvasRef.clientWidth,canvasRef.clientHeight,
    window.devicePixelRatio||1,renderScale,maximumDimension);
  if(canvasRef.width!==size.width||canvasRef.height!==size.height){
    canvasRef.width=size.width;
    canvasRef.height=size.height;
  }
}
function redraw(){
  // Recompute the backing store after hidden/preflight layout transitions.
  resizeCanvas();
  if(storedTerrainPatches){drawTerrainTextured(storedTerrainPatches,storedTerrainPixels,storedTerrainLines,storedTrackMesh,storedShapeBatches,storedShapePixels,storedRollingStockBatches);return;}
  const vertices=storedVertices,indices=storedIndices,trackLines=storedTrackLines||[];
  if(!gl || !vertices || !vertices.length || !indices || !indices.length) return;
  const count=vertices.length/3;
  let minX=Infinity,maxX=-Infinity,minZ=Infinity,maxZ=-Infinity,minY=Infinity,maxY=-Infinity;
  for(let i=0;i<count;i++){const x=vertices[i*3],y=vertices[i*3+1],z=vertices[i*3+2];minX=Math.min(minX,x);maxX=Math.max(maxX,x);minZ=Math.min(minZ,z);maxZ=Math.max(maxZ,z);minY=Math.min(minY,y);maxY=Math.max(maxY,y);}
  for(let i=0;i<trackLines.length;i+=3){minX=Math.min(minX,trackLines[i]);maxX=Math.max(maxX,trackLines[i]);minZ=Math.min(minZ,trackLines[i+2]);maxZ=Math.max(maxZ,trackLines[i+2]);minY=Math.min(minY,trackLines[i+1]);maxY=Math.max(maxY,trackLines[i+1]);}
  const centerX=(minX+maxX)/2,centerY=(minY+maxY)/2,centerZ=(minZ+maxZ)/2;
  const rotated=(x,z)=>{const dx=x-centerX,dz=z-centerZ;return [dx*Math.cos(rotation)-dz*Math.sin(rotation),dx*Math.sin(rotation)+dz*Math.cos(rotation)];};
  let rminX=Infinity,rmaxX=-Infinity,rminZ=Infinity,rmaxZ=-Infinity;
  const cosPitch=Math.cos(pitch),sinPitch=Math.sin(pitch);
  const projectedZ=(x,y,z)=>{const q=rotated(x,z);return q[1]*cosPitch+(y-centerY)*sinPitch;};
  for(let i=0;i<count;i++){const x=vertices[i*3],y=vertices[i*3+1],z=vertices[i*3+2],q=rotated(x,z),v=projectedZ(x,y,z);rminX=Math.min(rminX,q[0]);rmaxX=Math.max(rmaxX,q[0]);rminZ=Math.min(rminZ,v);rmaxZ=Math.max(rmaxZ,v);}
  for(let i=0;i<trackLines.length;i+=3){const x=trackLines[i],y=trackLines[i+1],z=trackLines[i+2],q=rotated(x,z),v=projectedZ(x,y,z);rminX=Math.min(rminX,q[0]);rmaxX=Math.max(rmaxX,q[0]);rminZ=Math.min(rminZ,v);rmaxZ=Math.max(rmaxZ,v);}
  const span=Math.max(1,rmaxX-rminX,rmaxZ-rminZ),aspect=canvasRef.width/canvasRef.height;
  const packed=new Float32Array(count*6);
  for(let i=0;i<count;i++){
    const x=vertices[i*3],y=vertices[i*3+1],z=vertices[i*3+2],q=rotated(x,z);
    let px=((q[0]-rminX)/span)*1.8-0.9, py=((projectedZ(x,y,z)-rminZ)/span)*1.8-0.9;
    px*=zoom;py*=zoom;
    if(aspect>1) py/=aspect; else px*=aspect;
    packed[i*6]=px; packed[i*6+1]=py; packed[i*6+2]=0;
    const h=maxY-minY>0?(y-minY)/(maxY-minY):0.5;
    packed[i*6+3]=0.18+0.32*h; packed[i*6+4]=0.38+0.38*h; packed[i*6+5]=0.16+0.22*h;
  }
  const vao=gl.createVertexArray();
  if(!vao) return;
  gl.bindVertexArray(vao);
  const vb=gl.createBuffer();
  if(!vb){gl.bindVertexArray(null);gl.deleteVertexArray(vao);return;}
  gl.bindBuffer(gl.ARRAY_BUFFER,vb);gl.bufferData(gl.ARRAY_BUFFER,packed,gl.STATIC_DRAW);
  const p=gl.getAttribLocation(program,"position");gl.enableVertexAttribArray(p);gl.vertexAttribPointer(p,3,gl.FLOAT,false,24,0);
  const c=gl.getAttribLocation(program,"color");gl.enableVertexAttribArray(c);gl.vertexAttribPointer(c,3,gl.FLOAT,false,24,12);
  const ib=gl.createBuffer();
  if(!ib){gl.bindVertexArray(null);gl.deleteBuffer(vb);gl.deleteVertexArray(vao);return;}
  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER,ib);gl.bufferData(gl.ELEMENT_ARRAY_BUFFER,new Uint32Array(indices),gl.STATIC_DRAW);
  gl.viewport(0,0,canvasRef.width,canvasRef.height);gl.clearColor(0.07,0.09,0.12,1);gl.clear(gl.COLOR_BUFFER_BIT|gl.DEPTH_BUFFER_BIT);
  gl.useProgram(program);gl.drawElements(gl.TRIANGLES,indices.length,gl.UNSIGNED_INT,0);
  gl.deleteBuffer(ib);
  if(trackLines.length){
    const linePacked=new Float32Array(trackLines.length/3*6);
    for(let i=0;i<trackLines.length/3;i++){
      const x=trackLines[i*3],z=trackLines[i*3+2],q=rotated(x,z);
      let px=((q[0]-rminX)/span)*1.8-0.9,py=((projectedZ(x,trackLines[i*3+1],z)-rminZ)/span)*1.8-0.9;
      px*=zoom;py*=zoom;if(aspect>1)py/=aspect;else px*=aspect;
      linePacked[i*6]=px;linePacked[i*6+1]=py;linePacked[i*6+2]=0.01;
      linePacked[i*6+3]=0.88;linePacked[i*6+4]=0.88;linePacked[i*6+5]=0.9;
    }
    const lineBuffer=gl.createBuffer();
    if(lineBuffer){
      gl.bindBuffer(gl.ARRAY_BUFFER,lineBuffer);gl.bufferData(gl.ARRAY_BUFFER,linePacked,gl.STREAM_DRAW);
      gl.vertexAttribPointer(p,3,gl.FLOAT,false,24,0);gl.vertexAttribPointer(c,3,gl.FLOAT,false,24,12);
      gl.drawArrays(gl.LINES,0,trackLines.length/3);
      gl.deleteBuffer(lineBuffer);
    }
  }
  gl.bindVertexArray(null);
  gl.deleteBuffer(vb);
  gl.deleteVertexArray(vao);
}


// Textured route path: one draw batch per original terrain patch so each patch
// keeps its source shader texture and source UV coordinates.
let terrainProgram, waterProgram, terrainTextures = [], uploadedTerrainPixels, storedTerrainPatches, storedTerrainPixels, storedTerrainLines, storedTrackMesh, storedShapeBatches, storedShapePixels;
let shapeProgram, shapeTextures = [], uploadedShapePixels, storedRollingStockBatches = [];
export function drawTerrainTextured(patches, textures, trackLines = [], trackMesh = null, shapeBatches = [], shapePixels = [], rollingStockBatches = []) {
  // Discard malformed source meshes independently so one corrupt WORLD tile
  // cannot prevent the rest of the route from rendering.
  storedTerrainPatches=sanitizeGeometryBatches(patches, 5);
  storedTerrainPixels=sanitizeTextureSources(textures);
  storedTerrainLines=isValidLineGeometry(trackLines) ? trackLines : [];
  storedTrackMesh=trackMesh && isValidIndexedGeometry(trackMesh.vertices, trackMesh.indices, 3)
    ? trackMesh : null;
  storedShapeBatches=sanitizeGeometryBatches(shapeBatches, 5);
  storedShapePixels=sanitizeTextureSources(shapePixels);
  storedRollingStockBatches=sanitizeGeometryBatches(rollingStockBatches, 5);
  lastSceneInputDiagnostics = {
    terrainSubmitted: Array.isArray(patches) ? patches.length : 0,
    terrainAccepted: storedTerrainPatches.length,
    terrainRejected: (Array.isArray(patches) ? patches.length : 0) - storedTerrainPatches.length,
    shapeSubmitted: Array.isArray(shapeBatches) ? shapeBatches.length : 0,
    shapeAccepted: storedShapeBatches.length,
    shapeRejected: (Array.isArray(shapeBatches) ? shapeBatches.length : 0) - storedShapeBatches.length,
    rollingStockSubmitted: Array.isArray(rollingStockBatches) ? rollingStockBatches.length : 0,
    rollingStockAccepted: storedRollingStockBatches.length,
    rollingStockRejected: (Array.isArray(rollingStockBatches) ? rollingStockBatches.length : 0) - storedRollingStockBatches.length,
    textureSourcesSubmitted: Array.isArray(textures) ? textures.length : 0,
    textureSourcesValid: storedTerrainPixels.filter(Boolean).length,
    textureSourcesRejected: storedTerrainPixels.filter(value => value === null).length
  };
  // Use the sanitized references for this draw as well as subsequent redraws.
  patches=storedTerrainPatches;
  textures=storedTerrainPixels;
  trackLines=storedTerrainLines;
  trackMesh=storedTrackMesh;
  shapeBatches=storedShapeBatches;
  shapePixels=storedShapePixels;
  rollingStockBatches=storedRollingStockBatches;
  if (!gl) return;
  if (!terrainProgram) {
    terrainProgram=createLinkedProgram(`#version 300 es
      in vec3 position; in vec2 uv; in vec3 normal;
      uniform vec3 cameraCenter; uniform vec4 cameraBasis; uniform vec4 cameraProjection; uniform float cameraAspect; uniform vec2 cameraDepth;
      out vec2 vUv; out vec3 vNormal;
      vec4 projectWorld(vec3 world){
        vec3 d=world-cameraCenter;
        float rx=d.x*cameraBasis.x-d.z*cameraBasis.y;
        float rz=d.x*cameraBasis.y+d.z*cameraBasis.x;
        float depth=max(cameraProjection.z,cameraProjection.x+rz*cameraBasis.z-d.y*cameraBasis.w);
        float vertical=d.y*cameraBasis.z+rz*cameraBasis.w;
        float px=rx*cameraProjection.y/depth*2.0/cameraProjection.w;
        float py=vertical*cameraProjection.y/depth*2.0/cameraProjection.w;
        if(cameraAspect>1.0) py/=cameraAspect; else px*=cameraAspect;
        float ndc=(cameraDepth.y+cameraDepth.x)/(cameraDepth.y-cameraDepth.x)
          -(2.0*cameraDepth.y*cameraDepth.x)/((cameraDepth.y-cameraDepth.x)*depth);
        return vec4(px,py,ndc,1.0);
      }
      void main(){ gl_Position=projectWorld(position); vUv=uv; vNormal=normal; }`,`#version 300 es
      precision highp float; in vec2 vUv; in vec3 vNormal;
      uniform sampler2D terrainTexture; uniform sampler2D overlayTexture;
      uniform bool hasTexture; uniform bool hasOverlay; uniform float overlayScale; out vec4 outColor;
      void main(){
        vec4 color=hasTexture ? texture(terrainTexture,vUv) : vec4(0.22,0.42,0.20,1.0);
        if(hasOverlay) color.rgb *= texture(overlayTexture,vUv*overlayScale).rgb*2.0;
        vec3 surfaceNormal=normalize(vNormal);
        float diffuse=0.42+0.58*max(dot(surfaceNormal,normalize(vec3(-0.4,0.85,0.3))),0.0);
        color.rgb*=diffuse;
        outColor=color;
      }`);
  }
  if (uploadedTerrainPixels !== textures) {
    for (const oldTexture of terrainTextures) gl.deleteTexture(oldTexture);
    terrainTextures = textures.map(uploadRgbaTexture);
    uploadedTerrainPixels = textures;
  }
  const all = patches;
  const waterPatches = all.filter(patch =>
    patch.waterVertices?.length === (patch.vertices.length / 5) * 3 &&
    isValidWaterGeometry(patch.waterVertices, patch.indices));
  // Rolling stock is a valid scene on its own (for example, while terrain
  // tiles are still streaming). Include it in the early-exit decision and
  // camera bounds; otherwise a train-only first frame silently remains black.
  const hasTrackMesh = !!trackMesh && trackMesh.vertices?.length > 0 && trackMesh.indices?.length > 0;
  const hasRollingStock = storedRollingStockBatches.length > 0;
  if(!all.length && !shapeBatches.length && !trackLines.length && !hasTrackMesh && !hasRollingStock) {
    resizeCanvas();
    gl.viewport(0,0,canvasRef.width,canvasRef.height);
    gl.clearColor(0.07,0.09,0.12,1);
    gl.clear(gl.COLOR_BUFFER_BIT|gl.DEPTH_BUFFER_BIT);
    return;
  }
  let minX=Infinity,maxX=-Infinity,minZ=Infinity,maxZ=-Infinity,minY=Infinity,maxY=-Infinity;
  const includeBounds = (vertices, stride) => {
    for(let i=0;i<vertices.length;i+=stride){
      const x=vertices[i],y=vertices[i+1],z=vertices[i+2];
      if(!Number.isFinite(x)||!Number.isFinite(y)||!Number.isFinite(z)) continue;
      minX=Math.min(minX,x);maxX=Math.max(maxX,x);
      minY=Math.min(minY,y);maxY=Math.max(maxY,y);
      minZ=Math.min(minZ,z);maxZ=Math.max(maxZ,z);
    }
  };
  for(const patch of all) includeBounds(patch.vertices,5);
  for(const batch of shapeBatches) includeBounds(batch.vertices,5);
  for(const batch of storedRollingStockBatches) includeBounds(batch.vertices,5);
  if(hasTrackMesh) includeBounds(trackMesh.vertices,3);
  for(let i=0;i<trackLines.length;i+=3){
    const x=trackLines[i],y=trackLines[i+1],z=trackLines[i+2];
    if(!Number.isFinite(x)||!Number.isFinite(y)||!Number.isFinite(z)) continue;
    minX=Math.min(minX,x);maxX=Math.max(maxX,x);
    minY=Math.min(minY,y);maxY=Math.max(maxY,y);
    minZ=Math.min(minZ,z);maxZ=Math.max(maxZ,z);
  }
  if(!Number.isFinite(minX)||!Number.isFinite(maxX)||!Number.isFinite(minY)||
      !Number.isFinite(maxY)||!Number.isFinite(minZ)||!Number.isFinite(maxZ)){
    gl.viewport(0,0,canvasRef.width,canvasRef.height);
    gl.clearColor(0.07,0.09,0.12,1);
    gl.clear(gl.COLOR_BUFFER_BIT|gl.DEPTH_BUFFER_BIT);
    return;
  }
  const sceneCenterX=(minX+maxX)/2,sceneCenterY=(minY+maxY)/2,sceneCenterZ=(minZ+maxZ)/2;
  const span=Math.max(1,maxX-minX,maxZ-minZ),aspect=canvasRef.width/canvasRef.height;
  const following = cameraFocus !== null;
  const centerX=following?cameraFocus[0]:sceneCenterX;
  const centerY=following?cameraFocus[1]:sceneCenterY;
  const centerZ=following?cameraFocus[2]:sceneCenterZ;
  // Keep the follow camera local to the consist. A route-wide 500 m view made
  // the locomotive too small to distinguish from the track overlay in gameplay.
  const viewSpan=following?Math.min(span,72):span;
  lastSceneSpan = viewSpan;
  const cos=Math.cos(rotation),sin=Math.sin(rotation);
  const cameraDistance=viewSpan*1.35/zoom,near=viewSpan*0.015,far=following?viewSpan*80:span*20,focal=cameraDistance*0.85;
  const cameraRadius=cameraDistance*Math.cos(pitch);
  lastSceneCameraPosition=[
    centerX-Math.sin(rotation)*cameraRadius,
    centerY+Math.sin(pitch)*cameraDistance,
    centerZ-Math.cos(rotation)*cameraRadius
  ];
  const project=(x,z,y=0)=>{
    const dx=x-centerX,dz=z-centerZ,dy=y-centerY;
    const rx=dx*cos-dz*sin,rz=dx*sin+dz*cos;
    const depth=cameraDistance+rz*Math.cos(pitch)-dy*Math.sin(pitch);
    const safeDepth=Math.max(near,depth);
    const vertical=dy*Math.cos(pitch)+rz*Math.sin(pitch);
    let px=rx*focal/safeDepth*2/viewSpan,py=vertical*focal/safeDepth*2/viewSpan;
    if(aspect>1)py/=aspect;else px*=aspect;
    const depthNdc=(far+near)/(far-near)-(2*far*near)/((far-near)*safeDepth);
    return [px,py,depthNdc];
  };
  project.camera = {
    center: [centerX, centerY, centerZ], basis: [cos, sin, Math.cos(pitch), Math.sin(pitch)],
    projection: [cameraDistance, focal, near, viewSpan], aspect, depth: [near, far]
  };
  resizeCanvas(); gl.viewport(0,0,canvasRef.width,canvasRef.height);
  gl.clearColor(0.07,0.09,0.12,1);gl.clear(gl.COLOR_BUFFER_BIT|gl.DEPTH_BUFFER_BIT);
  gl.enable(gl.DEPTH_TEST);gl.useProgram(terrainProgram);
  const vao=gl.createVertexArray();
  if(!vao) return;
  gl.bindVertexArray(vao);
  const p=gl.getAttribLocation(terrainProgram,"position"),uv=gl.getAttribLocation(terrainProgram,"uv");
  const n=gl.getAttribLocation(terrainProgram,"normal");
  gl.enableVertexAttribArray(p);gl.enableVertexAttribArray(uv);gl.enableVertexAttribArray(n);
  const sampler=gl.getUniformLocation(terrainProgram,"terrainTexture");
  const overlaySampler=gl.getUniformLocation(terrainProgram,"overlayTexture");
  const hasTexture=gl.getUniformLocation(terrainProgram,"hasTexture");
  const hasOverlay=gl.getUniformLocation(terrainProgram,"hasOverlay");
  const overlayScale=gl.getUniformLocation(terrainProgram,"overlayScale");
  applyProjectionUniforms(terrainProgram,project.camera);
  for(const patch of all){
    const vertexCount=patch.vertices.length/5;
    const hasNormals=isValidNormalBuffer(patch.normals,vertexCount);
    const terrainVertexBuffer=getCachedGpuVertexBuffer(patch,()=>{
      const packed=new Float32Array(vertexCount*8);
      for(let vertex=0;vertex<vertexCount;vertex++){
        const source=vertex*5,target=vertex*8;
        packed[target]=patch.vertices[source];packed[target+1]=patch.vertices[source+1];packed[target+2]=patch.vertices[source+2];
        packed[target+3]=patch.vertices[source+3];packed[target+4]=patch.vertices[source+4];
        packed[target+5]=hasNormals?patch.normals[vertex*3]:0;
        packed[target+6]=hasNormals?patch.normals[vertex*3+1]:1;
        packed[target+7]=hasNormals?patch.normals[vertex*3+2]:0;
      }
      return packed;
    });
    if(!terrainVertexBuffer) continue;
    gl.bindBuffer(gl.ARRAY_BUFFER,terrainVertexBuffer);
    gl.vertexAttribPointer(p,3,gl.FLOAT,false,32,0);
    gl.vertexAttribPointer(uv,2,gl.FLOAT,false,32,12);
    gl.vertexAttribPointer(n,3,gl.FLOAT,false,32,20);
    const terrainIndexBuffer = getCachedGpuIndexBuffer(patch.indices);
    if (!terrainIndexBuffer) continue;
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, terrainIndexBuffer);
    const valid=patch.textureIndex>=0&&terrainTextures[patch.textureIndex];
    const overlayValid=patch.overlayTextureIndex>=0&&terrainTextures[patch.overlayTextureIndex];
    gl.uniform1i(hasTexture,valid?1:0);
    gl.uniform1i(hasOverlay,overlayValid?1:0);
    gl.uniform1f(overlayScale,Number.isFinite(patch.overlayScale)&&patch.overlayScale>0?patch.overlayScale:32);
    if(valid){
      gl.activeTexture(gl.TEXTURE0);gl.bindTexture(gl.TEXTURE_2D,terrainTextures[patch.textureIndex]);gl.uniform1i(sampler,0);
    }
    if(overlayValid){
      gl.activeTexture(gl.TEXTURE1);gl.bindTexture(gl.TEXTURE_2D,terrainTextures[patch.overlayTextureIndex]);gl.uniform1i(overlaySampler,1);
    }
    gl.drawElements(gl.TRIANGLES,patch.indices.length,gl.UNSIGNED_INT,0);
  }
  gl.bindVertexArray(null);
  gl.deleteVertexArray(vao);
  if (waterPatches.length) {
    if (!waterProgram) {
      waterProgram = createLinkedProgram(`#version 300 es
        in vec3 position;
        void main(){ gl_Position=vec4(position,1.0); }`,
      `#version 300 es
        precision highp float;
        out vec4 outColor;
        void main(){ outColor=vec4(0.12,0.48,0.66,0.58); }`);
    }
    const waterVao = gl.createVertexArray();
    const waterVb = gl.createBuffer();
    if (waterVao && waterVb) {
      gl.bindVertexArray(waterVao);
      gl.bindBuffer(gl.ARRAY_BUFFER, waterVb);
      const waterPosition = gl.getAttribLocation(waterProgram, "position");
      gl.enableVertexAttribArray(waterPosition);
      gl.useProgram(waterProgram);
      gl.enable(gl.BLEND);
      gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
      gl.depthMask(false);
      for (const patch of waterPatches) {
        const source = patch.waterVertices;
        const projected = new Float32Array(source.length);
        for (let i = 0; i < source.length; i += 3) {
          const point = project(source[i], source[i + 2], source[i + 1]);
          projected[i] = point[0];
          projected[i + 1] = point[1];
          projected[i + 2] = point[2] - 0.00001;
        }
        gl.bufferData(gl.ARRAY_BUFFER, projected, gl.STREAM_DRAW);
        gl.vertexAttribPointer(waterPosition, 3, gl.FLOAT, false, 12, 0);
        const waterIb = gl.createBuffer();
        if (!waterIb) continue;
        gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, waterIb);
        gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint32Array(patch.indices), gl.STREAM_DRAW);
        gl.drawElements(gl.TRIANGLES, patch.indices.length, gl.UNSIGNED_INT, 0);
        gl.deleteBuffer(waterIb);
      }
      gl.depthMask(true);
      gl.disable(gl.BLEND);
      gl.bindVertexArray(null);
    }
    if (waterVb) gl.deleteBuffer(waterVb);
    if (waterVao) gl.deleteVertexArray(waterVao);
  }
  if(storedTrackMesh && storedTrackMesh.vertices && storedTrackMesh.indices) drawTrackTriangles(storedTrackMesh,project);
  if(trackLines.length) drawTrackOverlay(trackLines,project);
  // Keep the original draw order without allocating a merged array on every
  // camera redraw; route scenery and rolling stock can contain many batches.
  if(shapeBatches.length) drawTrackShapeBatches(shapeBatches,shapePixels,project);
  if(storedRollingStockBatches.length) drawTrackShapeBatches(storedRollingStockBatches,shapePixels,project);
  notifyCameraChanged();
}

export function updateSceneGeometry(patches, textures, trackLines = [], trackMesh = null,
  shapeBatches = [], shapePixels = [], rollingStockBatches = []) {
  drawTerrainTextured(patches, textures, trackLines, trackMesh, shapeBatches, shapePixels, rollingStockBatches);
}

export function updateAnimatedSceneGeometry(shapeBatches = [], shapePixels = [], rollingStockBatches = []) {
  storedShapeBatches = sanitizeGeometryBatches(shapeBatches, 5);
  storedShapePixels = sanitizeTextureSources(shapePixels);
  storedRollingStockBatches = sanitizeGeometryBatches(rollingStockBatches, 5);
  redraw();
}

export function updateRollingStockBatches(batches = []) {
  storedRollingStockBatches = sanitizeGeometryBatches(batches, 5);
  redraw();
}
/** Translate original MSTS/Open Rails shader names into browser material state. */
export function getShapeMaterialRenderState(material = {}, batch = {}) {
  const shader = String(material.shaderName ?? material.ShaderName ?? batch.shaderName ?? "").toLowerCase();
  const lighting = String(material.lightModelName ?? material.LightModelName ?? batch.lightModelName ?? "").toLowerCase();
  const blendMode = shader.startsWith("addatex") ? "additive"
    : shader.startsWith("blendatex") ? "alpha" : "opaque";
  return {
    blendMode,
    diffuse: shader.endsWith("diff"),
    alphaTest: Boolean(batch.alphaTest ?? batch.AlphaTest),
    zWrite: Number(material.zBufferMode ?? material.ZBufferMode ?? batch.zBufferMode ?? 1) !== 0,
    lightingModel: lighting
  };
}

function applyProjectionUniforms(targetProgram,camera){
  const center=gl.getUniformLocation(targetProgram,"cameraCenter");
  const basis=gl.getUniformLocation(targetProgram,"cameraBasis");
  const projection=gl.getUniformLocation(targetProgram,"cameraProjection");
  const aspect=gl.getUniformLocation(targetProgram,"cameraAspect");
  const depth=gl.getUniformLocation(targetProgram,"cameraDepth");
  gl.uniform3fv(center,camera.center);
  gl.uniform4fv(basis,camera.basis);
  gl.uniform4fv(projection,camera.projection);
  gl.uniform1f(aspect,camera.aspect);
  gl.uniform2fv(depth,camera.depth);
}

function drawTrackShapeBatches(batches,pixels,project){
  if(!batches.length) return;
  if(!shapeProgram){
    shapeProgram=createLinkedProgram(`#version 300 es
      in vec3 position; in vec2 uv0; in vec2 uv1; in vec2 uv2; in vec2 uv3; in vec3 worldPosition;
      uniform vec3 cameraCenter; uniform vec4 cameraBasis; uniform vec4 cameraProjection; uniform float cameraAspect; uniform vec2 cameraDepth; uniform float depthBias;
      out vec2 vUv0; out vec2 vUv1; out vec2 vUv2; out vec2 vUv3; out vec3 vWorldPosition;
      vec4 projectWorld(vec3 world){
        vec3 d=world-cameraCenter;
        float rx=d.x*cameraBasis.x-d.z*cameraBasis.y;
        float rz=d.x*cameraBasis.y+d.z*cameraBasis.x;
        float depth=max(cameraProjection.z,cameraProjection.x+rz*cameraBasis.z-d.y*cameraBasis.w);
        float vertical=d.y*cameraBasis.z+rz*cameraBasis.w;
        float px=rx*cameraProjection.y/depth*2.0/cameraProjection.w;
        float py=vertical*cameraProjection.y/depth*2.0/cameraProjection.w;
        if(cameraAspect>1.0) py/=cameraAspect; else px*=cameraAspect;
        float ndc=(cameraDepth.y+cameraDepth.x)/(cameraDepth.y-cameraDepth.x)
          -(2.0*cameraDepth.y*cameraDepth.x)/((cameraDepth.y-cameraDepth.x)*depth);
        return vec4(px,py,ndc,1.0);
      }
      void main(){
        gl_Position=projectWorld(position);
        gl_Position.z-=depthBias;
        vUv0=uv0; vUv1=uv1; vUv2=uv2; vUv3=uv3; vWorldPosition=worldPosition;
      }`,`#version 300 es
      precision highp float;
      in vec2 vUv0; in vec2 vUv1; in vec2 vUv2; in vec2 vUv3; in vec3 vWorldPosition;
      uniform sampler2D shapeTexture0; uniform sampler2D shapeTexture1;
      uniform sampler2D shapeTexture2; uniform sampler2D shapeTexture3;
      uniform bool hasTexture0; uniform bool hasTexture1; uniform bool hasTexture2; uniform bool hasTexture3;
      uniform bool alphaTest; uniform bool diffuseLighting;
      uniform int uvSource0; uniform int uvSource1; uniform int uvSource2; uniform int uvSource3;
      uniform vec2 uvScale0; uniform vec2 uvScale1; uniform vec2 uvScale2; uniform vec2 uvScale3;
      out vec4 outColor;
      vec2 sourceUv(int index){
        if(index==1) return vUv1;
        if(index==2) return vUv2;
        if(index==3) return vUv3;
        return vUv0;
      }
      void main(){
        vec4 color=vec4(0.38,0.40,0.43,1.0);
        if(hasTexture0) color=texture(shapeTexture0,sourceUv(uvSource0)*uvScale0);
        if(hasTexture1) color*=texture(shapeTexture1,sourceUv(uvSource1)*uvScale1);
        if(hasTexture2) color*=texture(shapeTexture2,sourceUv(uvSource2)*uvScale2);
        if(hasTexture3) color*=texture(shapeTexture3,sourceUv(uvSource3)*uvScale3);
        if(alphaTest && color.a<0.5) discard;
        if(diffuseLighting){
          vec3 normal=normalize(cross(dFdx(vWorldPosition),dFdy(vWorldPosition)));
          if(!gl_FrontFacing) normal=-normal;
          float diffuse=0.35+0.65*max(dot(normal,normalize(vec3(-0.4,0.85,0.3))),0.0);
          color.rgb*=diffuse;
        }
        outColor=color;
      }`);
  }
  if(uploadedShapePixels!==pixels){
    for(const oldTexture of shapeTextures) gl.deleteTexture(oldTexture);
    shapeTextures=pixels.map(uploadRgbaTexture);
    uploadedShapePixels=pixels;
  }
  gl.useProgram(shapeProgram);
  const vao=gl.createVertexArray();
  if(!vao) return;
  gl.bindVertexArray(vao);
  const vb=gl.createBuffer();
  if(!vb){gl.bindVertexArray(null);gl.deleteVertexArray(vao);return;}
  gl.bindBuffer(gl.ARRAY_BUFFER,vb);
  const attributeNames=["position","uv0","uv1","uv2","uv3","worldPosition"];
  const attributeLocations=attributeNames.map(name=>gl.getAttribLocation(shapeProgram,name));
  for(const location of attributeLocations) gl.enableVertexAttribArray(location);
  const samplers=[0,1,2,3].map(index=>gl.getUniformLocation(shapeProgram,`shapeTexture${index}`));
  const textureFlags=[0,1,2,3].map(index=>gl.getUniformLocation(shapeProgram,`hasTexture${index}`));
  const uvSources=[0,1,2,3].map(index=>gl.getUniformLocation(shapeProgram,`uvSource${index}`));
  const uvScales=[0,1,2,3].map(index=>gl.getUniformLocation(shapeProgram,`uvScale${index}`));
  const alphaTest=gl.getUniformLocation(shapeProgram,"alphaTest");
  const diffuseLighting=gl.getUniformLocation(shapeProgram,"diffuseLighting");
  const depthBias=gl.getUniformLocation(shapeProgram,"depthBias");
  applyProjectionUniforms(shapeProgram,project.camera);
  const textureParameter=(texture,slot,operation,binding,batch)=>{
    gl.activeTexture(gl.TEXTURE0+slot);
    gl.bindTexture(gl.TEXTURE_2D,texture);
    const address=operation?.textureAddressMode ?? operation?.TextureAddressMode ?? batch.textureAddressMode;
    const wrap=address===2?gl.MIRRORED_REPEAT:address===3||address===4?gl.CLAMP_TO_EDGE:gl.REPEAT;
    gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_WRAP_S,wrap);
    gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_WRAP_T,wrap);
    const filter=binding?.filterMode ?? binding?.FilterMode;
    if(filter===0){
      gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MIN_FILTER,gl.NEAREST);
      gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MAG_FILTER,gl.NEAREST);
    } else {
      gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MIN_FILTER,gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MAG_FILTER,gl.LINEAR);
    }
  };
  for(const batch of batches){
    if(!batch.vertices.length||!batch.indices.length) continue;
    const material=batch.material ?? batch.Material ?? {};
    const renderState=getShapeMaterialRenderState(material,batch);
    if(renderState.blendMode==="opaque") gl.disable(gl.BLEND);
    else {
      gl.enable(gl.BLEND);
      gl.blendFunc(gl.SRC_ALPHA,renderState.blendMode==="additive"?gl.ONE:gl.ONE_MINUS_SRC_ALPHA);
    }
    const vertexCount=batch.vertices.length/5;
    const channels=batch.textureCoordinateChannels ?? batch.TextureCoordinateChannels ?? [];
    const channelValue=(channel,index,axis)=>{
      const entry=channels[channel]?.[index];
      if(entry===undefined||entry===null) return 0;
      return Number(Array.isArray(entry)?entry[axis]:(axis===0?entry.x:entry.y))||0;
    };
    const packed=new Float32Array(vertexCount*14);
    for(let vertex=0;vertex<vertexCount;vertex++){
      const sourceOffset=vertex*5,targetOffset=vertex*14;
      const worldX=batch.vertices[sourceOffset],worldY=batch.vertices[sourceOffset+1],worldZ=batch.vertices[sourceOffset+2];
      packed[targetOffset]=worldX;packed[targetOffset+1]=worldY;packed[targetOffset+2]=worldZ;
      packed[targetOffset+3]=batch.vertices[sourceOffset+3];packed[targetOffset+4]=batch.vertices[sourceOffset+4];
      for(let channel=1;channel<4;channel++){
        packed[targetOffset+3+channel*2]=channelValue(channel,vertex,0);
        packed[targetOffset+4+channel*2]=channelValue(channel,vertex,1);
      }
      packed[targetOffset+11]=worldX;packed[targetOffset+12]=worldY;packed[targetOffset+13]=worldZ;
    }
    gl.bufferData(gl.ARRAY_BUFFER,packed,gl.STREAM_DRAW);
    const stride=56;
    for(let index=0;index<attributeLocations.length;index++)
      gl.vertexAttribPointer(attributeLocations[index],index===0||index===5?3:2,gl.FLOAT,false,stride,index===0?0:index===5?44:12+(index-1)*8);
    const batchIndexBuffer = getCachedGpuIndexBuffer(batch.indices);
    if (!batchIndexBuffer) continue;
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, batchIndexBuffer);

    const indexes=batch.textureIndexes ?? batch.TextureIndexes ?? [batch.textureIndex];
    const operations=material.uvOperations ?? material.UvOperations ?? [];
    const bindings=material.textureBindings ?? material.TextureBindings ?? [];
    const hasTexture=[];
    for(let slot=0;slot<4;slot++){
      const textureIndex=Number(indexes[slot] ?? -1);
      const valid=textureIndex>=0&&!!shapeTextures[textureIndex];
      hasTexture[slot]=valid;
      gl.uniform1i(textureFlags[slot],valid?1:0);
      const operation=operations[slot] ?? operations[0];
      const kind=String(operation?.kind ?? operation?.Kind ?? "").toLowerCase();
      const sourceIndex=Number(operation?.sourceUvIndex ?? operation?.SourceUvIndex ?? 0);
      gl.uniform1i(uvSources[slot],sourceIndex>=0&&sourceIndex<4?sourceIndex:0);
      const p3=Number(operation?.parameter3 ?? operation?.Parameter3 ?? 1);
      const p4=Number(operation?.parameter4 ?? operation?.Parameter4 ?? p3);
      let scale=[1,1];
      if(kind.includes("nonuniformscale")) scale=[p3,p4];
      else if(kind.includes("uniformscale")) scale=[p3,p3];
      gl.uniform2f(uvScales[slot],scale[0],scale[1]);
      if(valid){
        textureParameter(shapeTextures[textureIndex],slot,operation,bindings[slot],batch);
        gl.uniform1i(samplers[slot],slot);
      }
    }
    gl.uniform1i(alphaTest,renderState.alphaTest?1:0);
    gl.uniform1i(diffuseLighting,renderState.diffuse?1:0);
    gl.uniform1f(depthBias,(Number(batch.zBias)||0.0002)*0.0001);
    gl.depthMask(renderState.zWrite);
    gl.drawElements(gl.TRIANGLES,batch.indices.length,gl.UNSIGNED_INT,0);
    gl.depthMask(true);
  }
  gl.bindVertexArray(null);gl.deleteBuffer(vb);gl.deleteVertexArray(vao);
  gl.disable(gl.BLEND);
}

function drawTrackOverlay(trackLines,project){
  const packed=new Float32Array(trackLines.length/3*6);
  for(let i=0;i<trackLines.length/3;i++){
    const q=project(trackLines[i*3],trackLines[i*3+2],trackLines[i*3+1]);
    packed[i*6]=q[0];packed[i*6+1]=q[1];packed[i*6+2]=q[2]-0.0002;
    packed[i*6+3]=0.9;packed[i*6+4]=0.9;packed[i*6+5]=0.92;
  }
  // Existing color program accepts the same position/color layout.
  gl.useProgram(program);const vao=gl.createVertexArray();
  if(!vao) return;
  gl.bindVertexArray(vao);
  const b=gl.createBuffer();
  if(!b){gl.bindVertexArray(null);gl.deleteVertexArray(vao);return;}
  gl.bindBuffer(gl.ARRAY_BUFFER,b);gl.bufferData(gl.ARRAY_BUFFER,packed,gl.STREAM_DRAW);
  const p=gl.getAttribLocation(program,"position"),c=gl.getAttribLocation(program,"color");
  gl.enableVertexAttribArray(p);gl.vertexAttribPointer(p,3,gl.FLOAT,false,24,0);
  gl.enableVertexAttribArray(c);gl.vertexAttribPointer(c,3,gl.FLOAT,false,24,12);
  gl.drawArrays(gl.LINES,0,trackLines.length/3);gl.bindVertexArray(null);
  gl.deleteBuffer(b);gl.deleteVertexArray(vao);
}

function drawTrackTriangles(mesh,project){
  if(!mesh.vertices.length || !mesh.indices.length) return;
  const packed=new Float32Array(mesh.vertices.length/3*6);
  for(let i=0;i<mesh.vertices.length;i+=3){
    const q=project(mesh.vertices[i],mesh.vertices[i+2],mesh.vertices[i+1]);
    const o=(i/3)*6;
    packed[o]=q[0];packed[o+1]=q[1];packed[o+2]=q[2]-0.0002;
    packed[o+3]=0.38;packed[o+4]=0.40;packed[o+5]=0.43;
  }
  gl.useProgram(program);
  const vao=gl.createVertexArray();
  if(!vao) return;
  gl.bindVertexArray(vao);
  const vb=gl.createBuffer();
  if(!vb){gl.bindVertexArray(null);gl.deleteVertexArray(vao);return;}
  gl.bindBuffer(gl.ARRAY_BUFFER,vb);gl.bufferData(gl.ARRAY_BUFFER,packed,gl.STREAM_DRAW);
  const p=gl.getAttribLocation(program,"position"),color=gl.getAttribLocation(program,"color");
  gl.enableVertexAttribArray(p);gl.vertexAttribPointer(p,3,gl.FLOAT,false,24,0);
  gl.enableVertexAttribArray(color);gl.vertexAttribPointer(color,3,gl.FLOAT,false,24,12);
  const trackIndexBuffer = getCachedGpuIndexBuffer(mesh.indices);
  if(!trackIndexBuffer){gl.bindVertexArray(null);gl.deleteBuffer(vb);gl.deleteVertexArray(vao);return;}
  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER,trackIndexBuffer);
  gl.drawElements(gl.TRIANGLES,mesh.indices.length,gl.UNSIGNED_INT,0);
  gl.deleteBuffer(vb);gl.deleteVertexArray(vao);gl.bindVertexArray(null);
}
