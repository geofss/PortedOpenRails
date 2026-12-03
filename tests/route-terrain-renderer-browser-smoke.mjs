import assert from "node:assert/strict";
import { mkdir, stat, writeFile } from "node:fs/promises";
import { chromium } from "playwright-core";

const screenshotDir = process.env.RENDERER_SCREENSHOT_DIR || "artifacts/renderer-screenshots";
const baseUrl = process.env.PORTED_OPENRAILS_URL || "http://127.0.0.1:8765/";
const timeout = Number(process.env.REAL_ROUTE_TIMEOUT_MS || 4 * 60 * 1000);
const profileDir = process.env.CHROME_PROFILE_DIR || "artifacts/chromium-demo-model-1-profile";
await mkdir(screenshotDir, { recursive: true });
const context = await chromium.launchPersistentContext(profileDir, { headless: true, executablePath: process.env.CHROME_BIN || "/usr/bin/google-chrome", viewport: { width: 1600, height: 1000 }, deviceScaleFactor: 1, args: ["--enable-webgl", "--use-gl=angle", "--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
const page = await context.newPage();
const errors = { page: [], console: [], failedRequests: [] };
page.on("pageerror", e => errors.page.push(e.message));
page.on("console", m => { if (m.type() === "error") errors.console.push(m.text()); });
page.on("requestfailed", r => errors.failedRequests.push({ url: r.url(), error: r.failure()?.errorText }));
const pageShot = screenshotDir + "/real-demo-model-1-page.png";
const viewportShot = screenshotDir + "/real-demo-model-1-3d-viewport.png";
const diagnosticsPath = screenshotDir + "/real-demo-model-1-diagnostics.json";

async function saveEvidence(stage) {
  await page.screenshot({ path: pageShot, fullPage: true, timeout: 30000 }).catch(() => {});
  const canvas = page.locator(".route-world-canvas").last();
  if (await canvas.count().catch(() => 0)) await canvas.screenshot({ path: viewportShot, timeout: 30000 }).catch(() => {});
  const evidence = await page.evaluate(() => ({
    url: location.href,
    title: document.title,
    bodyText: document.body?.innerText?.slice(0, 30000) ?? "",
    canvases: [...document.querySelectorAll("canvas")].map(c => ({
      className: String(c.className), width: c.width, height: c.height,
      cssWidth: c.getBoundingClientRect().width, cssHeight: c.getBoundingClientRect().height
    })),
    rendererStatus: document.querySelector(".route-render-live-diagnostics")?.textContent ?? null,
    routeStats: [...document.querySelectorAll(".route-render-stats dt")].map(dt => ({ name: dt.textContent, value: dt.nextElementSibling?.textContent })),
    visibleErrors: [...document.querySelectorAll('[role="alert"], .error')].map(e => e.textContent).filter(Boolean)
  })).catch(e => ({ evaluationError: e.message }));
  await writeFile(diagnosticsPath, JSON.stringify({ stage, evidence, errors }, null, 2));
  return evidence;
}

try {
  await page.goto(baseUrl, { waitUntil: "domcontentloaded", timeout: 90000 });
  const warning = page.getByRole("dialog", { name: /Hardware compatibility notice/i });
  if (await warning.isVisible({ timeout: 15000 }).catch(() => false))
    await warning.getByRole("button", { name: /Okay, thanks/i }).click();

  // Persistent cached Chromium profile keeps Demo Model 1 in OPFS between CI runs.
  await page.waitForFunction(() => [...document.querySelectorAll("#or-main-route option")].some(o => o.value && o.value !== "-1"), null, { timeout });
  const routeOptions = await page.locator("#or-main-route option").evaluateAll(os => os.map(o => ({ value: o.value, text: o.textContent?.trim() })).filter(o => o.value && o.value !== "-1"));
  assert.ok(routeOptions.length, "Demo Model 1 must be indexed and selectable in the real app");

  const activity = page.locator("#or-main-activity");
  await activity.waitFor({ state: "visible", timeout: 30000 });
  const activities = await activity.locator("option").evaluateAll(os => os.map(o => o.value).filter(v => v && v !== "__explore__"));
  if (activities.length) {
    await activity.selectOption(activities[0]);
  } else {
    await activity.selectOption("__explore__");
    await page.waitForFunction(() => [...(document.querySelector("#or-explore-start")?.options ?? [])].some(o => o.value), null, { timeout });
    await page.locator("#or-explore-start").selectOption({ index: 1 });
    await page.waitForFunction(() => [...(document.querySelector("#or-explore-destination")?.options ?? [])].some(o => o.value), null, { timeout });
    await page.locator("#or-explore-destination").selectOption({ index: 1 });
  }

  const locomotive = page.locator("#or-main-locomotive");
  if (await locomotive.count()) {
    await page.waitForFunction(() => [...(document.querySelector("#or-main-locomotive")?.options ?? [])].some(o => o.value), null, { timeout });
    await locomotive.selectOption({ index: 1 });
  }
  await page.waitForFunction(() => {
    const b = [...document.querySelectorAll("button")].find(x => x.textContent?.trim() === "Start");
    return b && !b.disabled;
  }, null, { timeout });
  await page.getByRole("button", { name: /^Start$/ }).first().click();

  await page.locator(".route-world-canvas").waitFor({ state: "visible", timeout });
  await page.waitForFunction(() => {
    const c = document.querySelector(".route-world-canvas");
    const s = document.querySelector(".route-render-live-diagnostics")?.textContent ?? "";
    return c && c.width > 0 && c.height > 0 && !/waiting for the first simulation frame/i.test(s);
  }, null, { timeout });
  await page.waitForTimeout(12000);
  const evidence = await saveEvidence("real Demo Model 1 simulator");
  assert.ok(evidence.canvases.some(c => c.className.includes("route-world-canvas") && c.width > 0 && c.height > 0), "actual simulator canvas must have non-zero backing size");
  assert.ok(evidence.rendererStatus && !/waiting for the first simulation frame/i.test(evidence.rendererStatus), "actual simulator must report first-frame renderer diagnostics");
  assert.ok((await stat(viewportShot)).size > 1000, "actual 3D viewport screenshot must be captured");
  console.log("Real Demo Model 1 Chromium simulator smoke test passed.", JSON.stringify({ route: routeOptions[0], rendererStatus: evidence.rendererStatus, screenshots: [pageShot, viewportShot], diagnosticsPath, errors }));
} catch (error) {
  const evidence = await saveEvidence("FAILED: " + (error?.message ?? String(error)));
  console.error("Real Demo Model 1 Chromium simulator smoke test failed.", JSON.stringify({ pageShot, viewportShot, diagnosticsPath, rendererStatus: evidence.rendererStatus, errors }));
  throw error;
} finally {
  await context.close();
}
