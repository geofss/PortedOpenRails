import assert from "node:assert/strict";
import { mkdir, stat, writeFile } from "node:fs/promises";
import { chromium } from "playwright-core";

const screenshotDir = process.env.RENDERER_SCREENSHOT_DIR || "artifacts/renderer-screenshots";
const baseUrl = process.env.PORTED_OPENRAILS_URL || "http://127.0.0.1:8765/";
const timeout = Number(process.env.REAL_ROUTE_TIMEOUT_MS || 4 * 60 * 1000);
const startedAt = Date.now();
const deadline = startedAt + timeout;
let currentStage = "initializing";
const stageTimings = [];
const errors = { page: [], console: [], failedRequests: [] };
const routeLoadLog = [];
const rendererLoadLog = [];
const launcherLoadLog = [];
const pageShot = screenshotDir + "/real-demo-model-1-page.png";
const viewportShot = screenshotDir + "/real-demo-model-1-3d-viewport.png";
const diagnosticsPath = screenshotDir + "/real-demo-model-1-diagnostics.json";
let context;
// Playwright's page-side timeout can stop firing when Chromium's renderer is
// saturated. Keep a Node.js timer outside the browser process so a stuck page
// can never hold the GitHub Actions runner indefinitely.
const hardWatchdog = setTimeout(async () => {
  const finishedAt = Date.now();
  if (stageTimings.length && !stageTimings[stageTimings.length - 1].durationMs)
    stageTimings[stageTimings.length - 1].durationMs = finishedAt - stageTimings[stageTimings.length - 1].startedAtMs;
  const diagnostic = {
    stage: "HARD WATCHDOG: browser smoke test exceeded its deadline",
    currentStage,
    elapsedMs: finishedAt - startedAt,
    timeoutMs: timeout,
    stageTimings,
    errors,
    routeLoadLog: routeLoadLog.slice(-100),
    rendererLoadLog: rendererLoadLog.slice(-100),
    note: "Node.js watchdog fired independently of Chromium; renderer or Playwright operation did not return in time."
  };
  await writeFile(diagnosticsPath, JSON.stringify(diagnostic, null, 2)).catch(() => {});
  console.error("[smoke] HARD WATCHDOG terminated a stalled browser test.", JSON.stringify(diagnostic));
  // Do not await Chromium shutdown here: a wedged browser can also wedge close().
  // Exiting the Node process is the final hard stop; Actions will reap child processes.
  process.exit(124);
}, timeout + 15000);
function markStage(name) {
  const now = Date.now();
  if (stageTimings.length) stageTimings[stageTimings.length - 1].durationMs = now - stageTimings[stageTimings.length - 1].startedAtMs;
  currentStage = name;
  stageTimings.push({ name, startedAt: new Date(now).toISOString(), startedAtMs: now });
  console.log(`[smoke +${Math.round((now - startedAt) / 1000)}s] START ${name}`);
}
function remainingTimeout() {
  const remaining = deadline - Date.now();
  if (remaining <= 0) throw new Error(`Overall smoke-test deadline exceeded during: ${currentStage}`);
  return remaining;
}
function boundedTimeout(ms) { return Math.max(1, Math.min(ms, remainingTimeout())); }
const profileDir = process.env.CHROME_PROFILE_DIR || "artifacts/chromium-demo-model-1-profile";
await mkdir(screenshotDir, { recursive: true });
markStage("launch Chromium persistent profile");
context = await chromium.launchPersistentContext(profileDir, { timeout: boundedTimeout(60000), headless: true, executablePath: process.env.CHROME_BIN || "/usr/bin/google-chrome", viewport: { width: 1600, height: 1000 }, deviceScaleFactor: 1, args: ["--enable-webgl", "--use-gl=angle", "--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
const page = await context.newPage();
page.setDefaultTimeout(boundedTimeout(30000));
page.on("pageerror", e => errors.page.push(e.message));
page.on("console", m => {
  const message = m.text();
  if (m.type() === "error") errors.console.push(message);
  if (message.includes("[route-load]")) routeLoadLog.push({ atMs: Date.now() - startedAt, type: m.type(), message });
  if (message.includes("[renderer-load]")) rendererLoadLog.push({ atMs: Date.now() - startedAt, type: m.type(), message });
  if (message.includes("[launcher-load]")) launcherLoadLog.push({ atMs: Date.now() - startedAt, type: m.type(), message });
});
page.on("requestfailed", r => errors.failedRequests.push({ url: r.url(), error: r.failure()?.errorText }));
async function captureUiState() {
  return await page.evaluate(() => {
    const describe = element => {
      if (!element) return null;
      const style = getComputedStyle(element);
      const rect = element.getBoundingClientRect();
      return {
        tag: element.tagName,
        id: element.id || null,
        className: typeof element.className === "string" ? element.className : "",
        hidden: element.hidden,
        display: style.display,
        visibility: style.visibility,
        opacity: style.opacity,
        rect: { x: rect.x, y: rect.y, width: rect.width, height: rect.height },
        text: (element.innerText || element.textContent || "").trim().slice(0, 1200)
      };
    };
    const activity = document.querySelector('input[name="or-mode"][value="activity"]');
    const shell = document.querySelector(".shell");
    const simulation = document.querySelector(".simulation-screen");
    const errorUi = document.querySelector("#blazor-error-ui");
    return {
      url: location.href,
      title: document.title,
      readyState: document.readyState,
      bodyText: document.body?.innerText?.slice(0, 12000) ?? "",
      shell: describe(shell),
      activityRadio: describe(activity),
      activityRadioChecked: activity?.checked ?? null,
      modeSwitch: describe(document.querySelector(".or-mode-switch")),
      activityPanel: describe(document.querySelector("#or-main-activity")),
      simulationScreen: describe(simulation),
      simulationScreenHidden: simulation?.hidden ?? null,
      blazorErrorUi: describe(errorUi),
      blazorDisconnected: Boolean(document.querySelector(".blazor-error-boundary")) ||
        /disconnected|reconnect/i.test(document.body?.innerText || ""),
      routeOptions: [...document.querySelectorAll("#or-main-route option")].map(o => ({
        value: o.value, text: o.textContent?.trim()
      })).filter(o => o.value && o.value !== "-1").length,
      localStorageKeys: (() => { try { return Object.keys(localStorage); } catch { return ["<unavailable>"]; } })()
    };
  }).catch(e => ({ evaluationError: e.message }));
}
async function saveEvidence(stage) {
  const screenshotErrors = [];
  try {
    await page.screenshot({ path: pageShot, fullPage: true, timeout: 30000 });
  } catch (error) {
    screenshotErrors.push("page screenshot: " + (error?.message ?? String(error)));
  }

  // Screenshot the actual rendered canvas through a page clip. Locator.screenshot()
  // can silently fail for a WebGL canvas on Chromium runners; never swallow that
  // failure and then treat a missing file as a simulator failure.
  try {
    const canvas = page.locator(".route-world-canvas").last();
    await canvas.waitFor({ state: "visible", timeout: 15000 });
    const bounds = await canvas.boundingBox();
    if (!bounds || bounds.width < 1 || bounds.height < 1)
      throw new Error("3D canvas has no visible screenshot bounds: " + JSON.stringify(bounds));
    await page.screenshot({
      path: viewportShot,
      clip: {
        x: Math.max(0, bounds.x),
        y: Math.max(0, bounds.y),
        width: Math.min(bounds.width, (await page.evaluate(() => innerWidth)) - Math.max(0, bounds.x)),
        height: Math.min(bounds.height, (await page.evaluate(() => innerHeight)) - Math.max(0, bounds.y))
      },
      timeout: 30000
    });
    const viewportInfo = await stat(viewportShot);
    if (viewportInfo.size < 1000) throw new Error("3D viewport screenshot is unexpectedly small: " + viewportInfo.size + " bytes");
  } catch (error) {
    screenshotErrors.push("3D viewport screenshot: " + (error?.message ?? String(error)));
  }
  const [uiState, rendererEvidence] = await Promise.all([
    captureUiState(),
    page.evaluate(() => ({
      canvases: [...document.querySelectorAll("canvas")].map(c => ({
        className: String(c.className), width: c.width, height: c.height,
        cssWidth: c.getBoundingClientRect().width, cssHeight: c.getBoundingClientRect().height
      })),
      rendererStatus: document.querySelector(".route-render-live-diagnostics")?.textContent ?? null,
      routeStats: [...document.querySelectorAll(".route-render-stats dt")].map(dt => ({ name: dt.textContent, value: dt.nextElementSibling?.textContent })),
      visibleErrors: [...document.querySelectorAll('[role="alert"], .error')].map(e => e.textContent).filter(Boolean)
    })).catch(e => ({ evaluationError: e.message }))
  ]);
  const evidence = { uiState, ...rendererEvidence, screenshotErrors, routeLoadLog: routeLoadLog.slice(-100), rendererLoadLog: rendererLoadLog.slice(-100), launcherLoadLog: launcherLoadLog.slice(-100) };
  const finishedAt = Date.now();
  if (stageTimings.length && !stageTimings[stageTimings.length - 1].durationMs) stageTimings[stageTimings.length - 1].durationMs = finishedAt - stageTimings[stageTimings.length - 1].startedAtMs;
  await writeFile(diagnosticsPath, JSON.stringify({ stage, currentStage, elapsedMs: finishedAt - startedAt, stageTimings, evidence, errors }, null, 2));
  return evidence;
}

try {
  markStage("load application shell");
  await page.goto(baseUrl, { waitUntil: "domcontentloaded", timeout: boundedTimeout(90000) });
  const warning = page.getByRole("dialog", { name: /Hardware compatibility notice/i });
  // HardwareWarningDialog reads localStorage in OnAfterRenderAsync, so it can
  // appear after the initial DOMContentLoaded event. Wait for that async render
  // instead of checking visibility once and racing the component lifecycle.
  await page.waitForFunction(() => {
    const dialog = document.querySelector(".hardware-warning-dialog");
    let dismissed = false;
    try { dismissed = localStorage.getItem("portedOpenRails.hardwareWarning.dismissed") === "true"; } catch {}
    return Boolean(dialog) || dismissed;
  }, null, { timeout: boundedTimeout(15000) });
  if (await warning.isVisible().catch(() => false))
    await warning.getByRole("button", { name: /Okay, thanks/i }).click();

  // Persistent cached Chromium profile keeps Demo Model 1 in OPFS between CI runs.
  markStage("wait for Demo Model 1 route indexing");
  await page.waitForFunction(() => [...document.querySelectorAll("#or-main-route option")].some(o => o.value && o.value !== "-1"), null, { timeout: remainingTimeout() });
  const routeOptions = await page.locator("#or-main-route option").evaluateAll(os => os.map(o => ({ value: o.value, text: o.textContent?.trim() })).filter(o => o.value && o.value !== "-1"));
  assert.ok(routeOptions.length, "Demo Model 1 must be indexed and selectable in the real app");

  // A route option is added before SelectRoute finishes parsing route metadata,
  // building the TDB network, resolving the Explore path and creating the
  // connected traversal. Do not mistake that early option for a ready route.
  markStage("wait for complete route loading");
  await page.waitForFunction(() => {
    const route = document.querySelector("#or-main-route");
    return route && !route.disabled;
  }, null, { timeout: remainingTimeout() });

  // The persistent Chromium profile also persists launcher preferences. A prior
  // test/user session may have left the app in Timetable mode, which intentionally
  // hides the Activity selector. Force Activity mode through the real UI before
  // querying that conditional control; do not treat the hidden selector as a route
  // loading failure.
  markStage("select Activity mode");
  const activityMode = page.locator('input[name="or-mode"][value="activity"]');
  const launcherState = await captureUiState();
  if (!launcherState.shell || launcherState.shell.display === "none" ||
      launcherState.shell.visibility === "hidden" || launcherState.shell.rect?.width === 0 ||
      !launcherState.activityRadio || launcherState.activityRadio.display === "none" ||
      launcherState.activityRadio.visibility === "hidden" || launcherState.activityRadio.rect?.width === 0) {
    throw new Error("Launcher is not available after route indexing; UI state: " + JSON.stringify(launcherState));
  }
  // Interact with the visible label rather than requiring the native radio
  // input itself to be visible. Browsers may render the input as a tiny or
  // visually-hidden control while the associated label remains clickable.
  if (!(await activityMode.isChecked())) {
    const activityLabel = page.locator(".or-mode-switch label").filter({ has: activityMode });
    await activityLabel.waitFor({ state: "visible", timeout: boundedTimeout(10000) });
    await activityLabel.click();
  }
  await page.waitForFunction(() => {
    const radio = document.querySelector('input[name="or-mode"][value="activity"]');
    return radio?.checked === true;
  }, null, { timeout: boundedTimeout(10000) });

  const activity = page.locator("#or-main-activity");
  markStage("wait for activity selector");
  await activity.waitFor({ state: "visible", timeout: boundedTimeout(10000) });
  await activity.waitFor({ state: "attached", timeout: boundedTimeout(10000) });
  await page.waitForFunction(() => {
    const selector = document.querySelector("#or-main-activity");
    return selector && !selector.disabled;
  }, null, { timeout: boundedTimeout(10000) });
  const activities = await activity.locator("option").evaluateAll(os => os.map(o => o.value).filter(v => v && v !== "__explore__"));
  if (activities.length) {
    await activity.selectOption(activities[0]);
  } else {
    await activity.selectOption("__explore__");
    markStage("populate Explore start locations");
    await page.waitForFunction(() => [...(document.querySelector("#or-explore-start")?.options ?? [])].some(o => o.value), null, { timeout: remainingTimeout() });
    await page.locator("#or-explore-start").selectOption({ index: 1 });
    markStage("populate Explore destinations");
    await page.waitForFunction(() => [...(document.querySelector("#or-explore-destination")?.options ?? [])].some(o => o.value), null, { timeout: remainingTimeout() });
    await page.locator("#or-explore-destination").selectOption({ index: 1 });
  }

  const locomotive = page.locator("#or-main-locomotive");
  if (await locomotive.count()) {
    markStage("populate locomotive selector");
    const locomotivePopulationStartedAt = Date.now();
    await page.waitForFunction(() => {
      const selector = document.querySelector("#or-main-locomotive");
      const hasLocomotive = selector && [...selector.options].some(option => option.value);
      const catalogRejectedAll = document.body.innerText.includes(
        "No playable locomotive consist is selected.");
      return hasLocomotive || catalogRejectedAll;
    }, null, { timeout: Math.min(10000, remainingTimeout()) });
    const locomotivePopulation = await locomotive.evaluate(selector => ({
      optionCount: selector.options.length,
      playableOptions: [...selector.options].filter(option => option.value).length,
      disabled: selector.disabled,
      selectedValue: selector.value
    }));
    const locomotivePopulationMs = Date.now() - locomotivePopulationStartedAt;
    assert.ok(locomotivePopulation.playableOptions > 0,
      "playable locomotive selector must contain resolved original WagonShape assets");
    assert.ok(locomotivePopulationMs < 30000,
      "locomotive selector must populate without blocking the browser; " +
      JSON.stringify({ locomotivePopulationMs, ...locomotivePopulation }));
    await locomotive.selectOption({ index: 1 });
  }
  markStage("wait for Start button readiness");
  await page.waitForFunction(() => {
    const b = [...document.querySelectorAll("button")].find(x => x.textContent?.trim() === "Start");
    return b && !b.disabled;
  }, null, { timeout: remainingTimeout() });
  markStage("start real simulator");
  await page.getByRole("button", { name: /^Start$/ }).first().click({ noWaitAfter: true });
  await page.locator(".or-simulation-loading").waitFor({ state: "visible", timeout: remainingTimeout() });
  await page.waitForFunction(() => {
    const overlay = document.querySelector(".or-simulation-loading");
    const bar = overlay?.querySelector('[role="progressbar"]');
    return !!overlay && !!bar && overlay.textContent?.includes("Loading..");
  }, null, { timeout: remainingTimeout() });

  markStage("wait for 3D viewport canvas");
  try {
    await page.locator(".route-world-canvas").waitFor({ state: "visible", timeout: remainingTimeout() });
    await page.waitForFunction(() => {
      const c = document.querySelector(".route-world-canvas");
      const s = document.querySelector(".route-render-live-diagnostics")?.textContent ?? "";
      return c && c.width > 0 && c.height > 0 && !/waiting for the first simulation frame/i.test(s);
    }, null, { timeout: remainingTimeout() });
  } catch (error) {
    const state = await page.evaluate(() => ({
      bodyText: document.body?.innerText?.slice(-12000) ?? "",
      rendererErrors: [...document.querySelectorAll(".error,[role=alert],.route-viewer-fatal-error")]
        .map(element => element.textContent?.trim()).filter(Boolean),
      canvases: [...document.querySelectorAll("canvas")].map(canvas => ({
        className: canvas.className, width: canvas.width, height: canvas.height,
        cssWidth: Math.round(canvas.getBoundingClientRect().width),
        cssHeight: Math.round(canvas.getBoundingClientRect().height)
      })),
      loading: document.querySelector(".or-simulation-loading")?.innerText ?? null
    }));
    console.error("[smoke] VIEWPORT WAIT DIAGNOSTICS", JSON.stringify(state));
    throw error;
  }
  markStage("verify first simulation frame and settle");
  await page.waitForTimeout(Math.min(12000, remainingTimeout()));
  markStage("capture successful simulator evidence");
  const evidence = await saveEvidence("real Demo Model 1 simulator");
  assert.ok(evidence.canvases.some(c => c.className.includes("route-world-canvas") && c.width > 0 && c.height > 0), "actual simulator canvas must have non-zero backing size");
  assert.ok(evidence.rendererStatus && !/waiting for the first simulation frame/i.test(evidence.rendererStatus), "actual simulator must report first-frame renderer diagnostics");
  const trainBatchMatch = evidence.rendererStatus.match(/train batches\s+(\d+)/i);
  assert.ok(trainBatchMatch && Number(trainBatchMatch[1]) > 0,
    "playable Demo Model 1 acceptance requires at least one original rolling-stock render batch; renderer status: " + evidence.rendererStatus +
    "; visible diagnostics: " + JSON.stringify(evidence.visibleErrors));
  const gameCanvas = evidence.canvases.find(c => c.className.includes("route-world-canvas"));
  assert.ok(gameCanvas.cssWidth >= 0.9 * 1600 && gameCanvas.cssHeight >= 0.9 * 1000,
    "simulation canvas must occupy the full browser viewport; actual dimensions: " + JSON.stringify(gameCanvas));
  assert.ok((await stat(viewportShot)).size > 1000, "actual 3D viewport screenshot must be captured");
  console.log("Real Demo Model 1 Chromium simulator smoke test passed.", JSON.stringify({ route: routeOptions[0], rendererStatus: evidence.rendererStatus, screenshots: [pageShot, viewportShot], diagnosticsPath, errors }));
} catch (error) {
  console.error(`[smoke +${Math.round((Date.now() - startedAt) / 1000)}s] FAILED in ${currentStage}: ${error?.message ?? String(error)}`);
  const evidence = await saveEvidence("FAILED in " + currentStage + ": " + (error?.message ?? String(error)));
  console.error("Real Demo Model 1 Chromium simulator smoke test failed.", JSON.stringify({ failedStage: currentStage, elapsedMs: Date.now() - startedAt, stageTimings, pageShot, viewportShot, diagnosticsPath, rendererStatus: evidence.rendererStatus, errors }));
  throw error;
} finally {
  await Promise.race([context?.close().catch(() => {}), new Promise(resolve => setTimeout(resolve, 10000))]);
  clearTimeout(hardWatchdog);
}
