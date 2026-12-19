// Exercise the native Tauri bridge and real renderer in an isolated WebView2.
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { once } from "node:events";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync } from "node:fs";
import { rm } from "node:fs/promises";
import { join, resolve } from "node:path";
import { setTimeout as delay } from "node:timers/promises";
import { chromium } from "playwright-core";
import { createServer } from "vite";

assert.equal(process.platform, "win32", "Run this smoke test on Windows with WebView2.");
const root = resolve(import.meta.dirname, "../../..");
const bin = resolve(root, process.env.CARGO_TARGET_DIR || "target", "debug");
const cli = join(bin, "ablebase.exe");
const desktop = join(bin, "ablebase-desktop.exe");
assert.ok(existsSync(cli) && existsSync(desktop), "Build ablebase-cli and ablebase-desktop first.");
const scratch = join(root, "dogfood");
mkdirSync(scratch, { recursive: true });
const dir = mkdtempSync(join(scratch, "desktop-smoke-"));
const db = join(dir, "demo.db");
const profile = join(dir, "webview");
const env = {
  ...process.env,
  ABLEBASE_DB: db,
  APPDATA: join(dir, "roaming"),
  LOCALAPPDATA: join(dir, "local"),
  WEBVIEW2_USER_DATA_FOLDER: profile,
  WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: "--remote-debugging-port=0 --remote-debugging-address=127.0.0.1",
};

async function connect(app) {
  const portFile = join(profile, "EBWebView", "DevToolsActivePort");
  for (let i = 0; i < 300; i++) {
    assert.equal(app.exitCode, null, "Desktop exited before WebView2 connected");
    if (existsSync(portFile)) {
      const port = Number(readFileSync(portFile, "utf8").split(/\s/)[0]);
      if (port) return chromium.connectOverCDP("http://127.0.0.1:" + port, { timeout: 15000 });
    }
    await delay(100);
  }
  throw new Error("WebView2 did not start in the smoke test profile");
}

async function exercise(page) {
  page.setDefaultTimeout(20000);
  const errors = [];
  page.on("pageerror", error => errors.push(error.message));
  const find = selector => page.locator(selector);
  const button = name => page.getByRole("button", { name, exact: true });
  const click = name => button(name).click();
  const dialog = find("dialog[open]");
  const save = async () => {
    await click("Save changes");
    await dialog.waitFor({ state: "hidden" });
    await find(".save-menu").waitFor();
  };

  await find(".db").waitFor({ state: "attached" });
  assert.equal(await find(".db").getAttribute("title"), db, "Refusing to edit a different library");
  await find(".templates a").first().waitFor();
  await click("Skills");
  const search = find(".list input[type=search]");
  await search.fill("pyth");
  assert.deepEqual(await find(".results button").allTextContents(), ["Python"]);
  await search.fill("no-such-skill");
  await find(".results [role=status]").waitFor();
  await search.fill("");
  await find(".results button").first().waitFor();

  for (const [width, height] of [[900, 600], [1280, 700]]) {
    await page.setViewportSize({ width, height });
    assert.deepEqual(await page.evaluate(() => [innerWidth, innerHeight]), [width, height]);
    const overflow = await page.evaluate(() => {
      const root = document.documentElement;
      return [root.scrollWidth - root.clientWidth, root.scrollHeight - root.clientHeight];
    });
    assert.deepEqual(overflow, [0, 0], "Unexpected Library scrollbars at " + width + "x" + height);
  }
  console.log("Passed Library search and Windows sizing");

  await find(".templates a").filter({ hasText: "Student" }).click();
  await find('.starters button[aria-pressed="true"]').filter({ hasText: "Student" }).waitFor();
  assert.equal(await find(".starters button").count(), 9);
  await find(".starters button").filter({ hasText: "Professional" }).click();
  const build = button("Build resume");
  const bounds = await build.boundingBox();
  assert.ok(bounds && bounds.y + bounds.height <= 700, "Build action below the fold");
  await build.click();
  await find(".svg-viewport a").first().waitFor();
  assert.ok(readdirSync(join(env.LOCALAPPDATA, "ablebase", "output")).some(f => f.endsWith(".pdf")),
    "Expected the preview PDF in the disposable profile. Rebuild the debug executables.");
  const target = id => find('.svg-viewport a[*|href="block:' + id + '"]');
  const role = target("experience/cascade-ta");
  const dates = await role.evaluateAll(nodes => nodes.map(node => node.getBoundingClientRect().left));
  assert.ok(dates.length >= 2 && dates.at(-1) > dates[0], "Expected an editable date beside the title");
  await role.last().click();
  assert.equal(await dialog.getByLabel("Start date").inputValue(), "2025-01");
  await dialog.getByLabel("Title or name").fill("Demo Assistant");
  await dialog.getByLabel("Start date").fill("2024-02");
  await save();
  await role.first().click();
  assert.equal(await dialog.getByLabel("Title or name").inputValue(), "Demo Assistant");
  assert.equal(await dialog.getByLabel("Start date").inputValue(), "2024-02");
  await click("Cancel");

  const bullet = target("experience/cascade-ta:0");
  const lines = "First sentence.\nSecond sentence.";
  await bullet.first().click();
  await dialog.locator("textarea").fill(lines);
  await save();
  await bullet.nth(1).click();
  assert.equal(await dialog.locator("textarea").inputValue(), lines);
  const longBullet = Array.from({ length: 65 }, (_, i) => "Demo line " + (i + 1)).join("\n");
  await dialog.locator("textarea").fill(longBullet);
  await save();
  await page.getByText(/overflows target by/).waitFor();
  assert.ok(await find(".svg-viewport svg").count() > 1, "Overflow should keep all pages");
  await bullet.last().click();
  assert.equal(await dialog.locator("textarea").inputValue(), longBullet);
  await click("Cancel");
  await click("Undo");
  await page.getByText(/overflows target by/).waitFor({ state: "hidden" });
  await find(".save-menu").waitFor();
  assert.equal(await find(".svg-viewport svg").count(), 1);
  console.log("Passed templates, PDF entry edits, multiline bullets and overflow recovery");

  await find("a.back").click();
  await page.getByRole("combobox", { name: "Format", exact: true }).selectOption("docx");
  await click("Build resume");
  await find(".word").waitFor();
  assert.ok(!(await find(".word").innerText()).includes("Demo Assistant"), "Edit leaked into another draft");
  await find("aside .entry").first().click();
  const wording = find("aside textarea:visible").first();
  await wording.fill("Discard this wording");
  await button("Discard").waitFor();
  assert.equal(await find(".save-menu").count(), 0, "Export enabled with unapplied edits");
  await click("Discard");
  await find(".save-menu").waitFor();
  assert.equal(await wording.inputValue(), "");
  await wording.fill("Applied smoke test summary");
  await click("Apply all");
  const edited = find(".word").getByText("Applied smoke test summary");
  await edited.waitFor();
  await click("Undo");
  await edited.waitFor({ state: "hidden" });
  await find(".save-menu").waitFor();
  assert.match(await find(".word").innerText(), /CS student/);
  await find("a.back").click();
  await find(".form textarea").fill("Required skills include Python and SQL.");
  await click("Review skills");
  await find(".review input[type=search]").fill("rus");
  await find(".review select").selectOption({ label: "Rust" });
  await find(".review .added").filter({ hasText: "Rust" }).waitFor();
  assert.deepEqual(errors, []);
  console.log("Passed Word draft isolation, pending edits, undo and job skill search");
}

let server, app, browser, page;
let passed = false;
try {
  const fixture = readFileSync(join(root, "fixtures/demo/seed.jsonl"), "utf8");
  for (const input of fixture.trim().split(/\r?\n/)) {
    const result = execFileSync(cli, ["--db", db, "json"], { input, cwd: dir, env, encoding: "utf8" });
    assert.equal(JSON.parse(result).ok, true, "Failed to seed demo library");
  }
  server = await createServer({ server: { host: "127.0.0.1", port: 1420, strictPort: true } });
  await server.listen();
  app = spawn(desktop, [], { cwd: dir, env, stdio: "inherit" });
  await once(app, "spawn");
  browser = await connect(app);
  const context = browser.contexts()[0];
  page = context.pages()[0] ?? await context.waitForEvent("page", { timeout: 15000 });
  await exercise(page);
  passed = true;
} catch (error) {
  console.error("Smoke test failed. Diagnostics in " + dir);
  if (page && await page.locator(".db").getAttribute("title", { timeout: 500 }).catch(() => "") === db) {
    await page.screenshot({ path: join(dir, "failure.png"), timeout: 3000 }).catch(() => {});
  }
  throw error;
} finally {
  await browser?.close().catch(() => {});
  if (app?.pid && app.exitCode === null && !app.signalCode) {
    const exited = once(app, "exit");
    app.kill();
    await exited;
  }
  await server?.close();
  // WebView2 subprocesses can finish flushing the profile after the Tauri host exits.
  if (passed) await rm(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 150 });
}
