// Exercise the native Tauri bridge and real renderer in an isolated WebView2.
import { seed } from "../../../scripts/demo.mjs";
import { createHash } from "node:crypto";
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { existsSync, mkdirSync, mkdtempSync, readFileSync } from "node:fs";
import { rm } from "node:fs/promises";
import { join, resolve } from "node:path";
import { setTimeout as delay } from "node:timers/promises";
import { chromium } from "playwright-core";
import { createServer } from "vite";

assert.equal(
  process.platform,
  "win32",
  "Run this smoke test on Windows with WebView2.",
);
const root = resolve(import.meta.dirname, "../../..");
const bin = resolve(root, process.env.CARGO_TARGET_DIR || "target", "debug");
const cli = join(bin, "ablebase.exe");
const desktop = join(bin, "ablebase-desktop.exe");
assert.ok(
  existsSync(cli) && existsSync(desktop),
  "Build ablebase-cli and ablebase-desktop first.",
);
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
  WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:
    "--remote-debugging-port=0 --remote-debugging-address=127.0.0.1",
};

async function connect(app) {
  const portFile = join(profile, "EBWebView", "DevToolsActivePort");
  for (let i = 0; i < 300; i++) {
    assert.equal(
      app.exitCode,
      null,
      "Desktop exited before WebView2 connected",
    );
    if (existsSync(portFile)) {
      const port = Number(readFileSync(portFile, "utf8").split(/\s/)[0]);
      if (port)
        return chromium.connectOverCDP("http://127.0.0.1:" + port, {
          timeout: 15000,
        });
    }
    await delay(100);
  }
  throw new Error("WebView2 did not start in the smoke test profile");
}

async function exercise(page) {
  page.setDefaultTimeout(22000);
  const errors = [];
  page.on("pageerror", (error) => errors.push(error.message));
  const find = (selector) => page.locator(selector);
  const button = (name) => page.getByRole("button", { name, exact: true });
  const click = (name) => button(name).click();
  const field = (name) => page.getByLabel(name, { exact: true });
  const drafts = () => find('nav a[href="/build"]').click();
  const ready = async () => {
    await button("Export PDF").waitFor();
    await page.waitForFunction(
      () => !document.querySelector(".editor fieldset:disabled"),
    );
    await page.waitForFunction(
      () => document.querySelector(".proof img")?.naturalWidth > 0,
    );
  };
  const experience = async () => {
    const section = find(".section")
      .filter({ has: find("summary").filter({ hasText: /Experience/ }) })
      .first();
    if (!(await section.evaluate((el) => el.open)))
      await section.locator("summary").first().click();
    return section;
  };
  const exportBoth = async () => {
    const id = decodeURIComponent(
      new URL(page.url()).pathname.split("/").at(-1),
    );
    let first;
    for (const format of ["pdf", "docx"]) {
      const path = join(dir, id.replaceAll("/", "-") + "." + format);
      const reply = await page.evaluate(
        ({ db, params }) =>
          window.__TAURI_INTERNALS__.invoke("api", {
            path: db,
            request: { schema_version: 3, command: "resume.export", params },
          }),
        { db, params: { resume_id: id, format, path } },
      );
      assert.ok(reply.ok, JSON.stringify(reply.error));
      const { resume_id, revision, document_map } = reply.result;
      assert.equal(resume_id, id);
      if (first) {
        assert.equal(revision, first.revision);
        assert.deepEqual(document_map, first.document_map);
      } else first = reply.result;
      const bullet = document_map.find((item) => item.kind === "bullet");
      const role = document_map.find((item) => item.id === bullet?.parent_id);
      assert.equal(role?.kind, "role");
      if (bullet.source_id)
        assert.ok(bullet.source_id.startsWith(role.source_id + ":"));
      assert.equal(
        reply.result.sha256,
        createHash("sha256").update(readFileSync(path)).digest("hex"),
      );
    }
    return id;
  };
  await find(".db").waitFor({ state: "attached" });
  assert.equal(
    await find(".db").getAttribute("title"),
    db,
    "Refusing to edit a different library",
  );
  await field("Search library").fill("pyth");
  await page
    .getByRole("button", { name: /^Python/ })
    .first()
    .waitFor();
  for (const [width, height] of [
    [900, 600],
    [1280, 700],
  ]) {
    await page.setViewportSize({ width, height });
    assert.ok(
      await page.evaluate(
        () => document.documentElement.scrollWidth <= innerWidth,
      ),
      "Library overflows horizontally",
    );
  }

  await field("Search library").fill("");
  await click("New entry");
  await field("Title").fill("Smoke role");
  await field("Organization").fill("Smoke team");
  await field("Skill").fill("Test automation");
  await click("Save entry");
  await page.getByText("Entry saved", { exact: true }).waitFor();
  await field("Search library").fill("Test automation");
  await page
    .getByRole("button", { name: /^Test automation/ })
    .first()
    .waitFor();

  let start = performance.now();
  await drafts();
  const capture = async (name) => {
    if (process.env.ABLEBASE_SMOKE_CAPTURE)
      await page.screenshot({
        path: join(scratch, name + ".png"),
        fullPage: true,
      });
  };
  await page.waitForFunction(
    () => document.querySelector(".gallery img")?.naturalWidth > 0,
  );
  await click("Use Technical template");
  assert.equal(
    await page
      .getByRole("combobox", { name: "Template", exact: true })
      .inputValue(),
    "technical",
  );
  for (const width of [390, 1280]) {
    await page.setViewportSize({ width, height: 760 });
    await page.waitForFunction(() => {
      const gallery = document.querySelector(".gallery");
      const card = gallery
        .querySelector('[aria-pressed="true"]')
        .getBoundingClientRect();
      const box = gallery.getBoundingClientRect();
      return card.left >= box.left - 1 && card.right <= box.right + 1;
    });
    await capture("templates-" + width);
    assert.ok(
      await page.evaluate(
        () => document.documentElement.scrollWidth <= innerWidth,
      ),
      "Template gallery overflows horizontally",
    );
  }
  await click("Use Professional template");
  await field("Résumé name").fill("First manual draft");
  await click("Create draft");
  await click("Contact details");
  await field("Full name").fill("Alex Rivera");
  await click("Save changes");
  await ready();
  await (await experience()).getByText("Add role", { exact: true }).click();
  await field("Title").fill("Demo Assistant");
  await field("Organization").fill("Cascade");
  await field("Bullets (one per line)").fill("Built an ETL pipeline.");
  await click("Preview changes");
  await page.getByText("Unsaved preview", { exact: true }).waitFor();
  assert.equal(await button("Export PDF").count(), 0);
  await click("Save changes");
  await ready();
  const manual = await exportBoth();
  // Exercise the desktop-only command without launching an external application.
  await assert.rejects(
    page.evaluate(() =>
      window.__TAURI_INTERNALS__.invoke("open_word_export", {
        receiptId: "unknown",
      }),
    ),
    /Export this Word file again/,
  );
  await capture("proof");
  await find(".proof")
    .getByRole("button", { name: /Edit .*Built an ETL pipeline/ })
    .first()
    .click();
  assert.equal(await field("Text").inputValue(), "Built an ETL pipeline.");
  await click("Discard");
  console.log(
    "Manual and both exports (ms)",
    Math.round(performance.now() - start),
  );
  await experience();
  await click("Demo Assistant");
  await field("Title").fill("Discard me");
  await drafts();
  await page.getByRole("dialog").getByText("Cancel").click();
  assert.equal(await field("Title").inputValue(), "Discard me");
  await click("Discard");
  await click("Undo");
  await page.getByText("Revision 4", { exact: true }).waitFor();
  await click("Redo");
  await page.getByText("Revision 5", { exact: true }).waitFor();
  await experience();
  await click("Demo Assistant");
  assert.equal(await field("Title").inputValue(), "Demo Assistant");
  await field("Title").fill("Discard on navigation");
  start = performance.now();
  await drafts();
  await page.getByRole("dialog").getByText("Continue").click();
  await click("Generate from library");
  const posting = field("Posting (optional)");
  await posting.fill("Python and R required");
  await click("Review matches");
  await page.getByText("1 skill selected").waitFor();
  await page.getByText("Needs your call").waitFor();
  const ambiguous = find(".choice")
    .filter({ hasText: "missing context" })
    .locator("input");
  assert.equal(await ambiguous.isChecked(), false);
  await ambiguous.check();
  await page.getByText("2 skills selected").waitFor();
  await page.getByText("Add skills from your library").click();
  await field("Show general résumé suggestions first").check();
  await field("Find skills").fill("Test automation");
  await find(".options.list input").click();
  await page.getByText("Added by you").waitFor();
  await page.getByText("3 skills selected").waitFor();
  await capture("match-review");
  await click("Clear selection");
  await page.getByText("0 skills selected").waitFor();
  assert.ok(await button("Build résumé").isEnabled());
  await posting.fill(
    readFileSync(join(root, "fixtures/demo/posting.txt"), "utf8"),
  );
  assert.ok(await button("Build résumé").isDisabled());
  await click("Review matches");
  await click("Build résumé");
  await ready();
  await click("Design and page target");
  const paper = page.getByRole("combobox", { name: "Paper size", exact: true });
  assert.equal(await paper.inputValue(), "us-letter");
  assert.ok(await field("Show GPA").isChecked());
  await field("Design name").fill("A4 application");
  await paper.selectOption("a4");
  await field("Show GPA").uncheck();
  await field("Show project type").check();
  await field("Body text size (pt)").fill("10");
  await click("Save design");
  await ready();
  await click("Design and page target");
  assert.equal(await field("Design name").inputValue(), "A4 application");
  assert.equal(await paper.inputValue(), "a4");
  assert.equal(await field("Body text size (pt)").inputValue(), "10");
  assert.equal(await field("Show GPA").isChecked(), false);
  assert.ok(await field("Show project type").isChecked());
  await click("Cancel");
  await ready();
  const tailored = await exportBoth();
  assert.notEqual(manual, tailored);
  console.log(
    "Tailored and both exports (ms)",
    Math.round(performance.now() - start),
  );

  start = performance.now();
  const section = await experience();
  const role = section.locator(".wording").first();
  assert.notEqual(await role.innerText(), "Demo Assistant");
  await role.click();
  await field("Title").fill("Updated role");
  await click("Save changes");
  await ready();
  await experience();
  await section
    .locator("summary")
    .filter({ hasText: /role options|entry options/ })
    .first()
    .click();
  await section.getByText("Save to library", { exact: true }).first().click();
  assert.equal(await field("Shared change").inputValue(), "update");
  await click("Preview library change");
  await page.getByText("Updated role", { exact: true }).waitFor();
  await click("Confirm library change");
  await ready();
  assert.equal(await exportBoth(), tailored);
  console.log(
    "Shared correction and both exports (ms)",
    Math.round(performance.now() - start),
  );
  await drafts();
  await click("Generate from library");
  await click("Build résumé");
  await ready();
  await experience();
  await button("Updated role").waitFor();
  // Interleave requests to two libraries and fail an export before publication.
  const other = join(dir, "other.db");
  const blocked = join(dir, "wrong-extension.docx");
  const isolated = await page.evaluate(
    async ({ db, other, blocked, manual }) => {
      const call = (path, command, params = {}) =>
        window.__TAURI_INTERNALS__.invoke("api", {
          path,
          request: { schema_version: 3, command, params },
        });
      const created = await call(other, "library.create");
      if (!created.ok) throw Error(created.error.message);
      const results = await Promise.all([
        call(db, "resume.get", { resume_id: manual }),
        call(other, "resume.create", { label: "Other draft" }),
        call(db, "resume.export", {
          resume_id: manual,
          format: "pdf",
          path: blocked,
        }),
        call(other, "resume.get", { resume_id: manual }),
      ]);
      return {
        outcomes: results.map((r) => r.ok),
        receipts: (await call(db, "resume.exports", { resume_id: manual }))
          .result.exports.length,
        labels: (await call(other, "resume.list")).result.resumes.map(
          (r) => r.label,
        ),
      };
    },
    { db, other, blocked, manual },
  );
  assert.deepEqual(isolated, {
    outcomes: [true, true, false, false],
    receipts: 2,
    labels: ["Other draft"],
  });
  assert.ok(!existsSync(blocked));
  // A failed open cannot replace the active library.
  const result = await page.evaluate(
    (path) =>
      window.__TAURI_INTERNALS__.invoke("open_db", { path, create: false }),
    join(dir, "missing.db"),
  );
  assert.equal(result.ok, false);
  assert.equal(await find(".db").getAttribute("title"), db);
  await find('nav a[href="/settings"]').click();
  await page.getByText("Local ranking", { exact: true }).waitFor();
  const updates = find("section").filter({ has: button("Check for updates") });
  await updates.getByText(/^Ablebase \d+\./).waitFor();
  await click("Check for updates");
  await updates.getByRole("status").filter({ hasText: /\S/ }).waitFor();
  await page.waitForFunction(
    () => !document.querySelector("fieldset:disabled"),
  );
  await find('nav a[href="/"]').click();
  await field("Search library").fill("Updated role");
  await page
    .getByRole("button", { name: /^Updated role/ })
    .first()
    .waitFor();
  await drafts();
  const template = page.getByRole("combobox", {
    name: "Template",
    exact: true,
  });
  await template.selectOption("blank");
  await page.getByText("Sections (0)", { exact: true }).click();
  const addSection = async (label) => {
    await field("Section type").selectOption({ label });
    await click("Add section");
  };
  await addSection("Education");
  await addSection("Coursework");
  await page
    .getByText("Coursework", { exact: true })
    .filter({ visible: true })
    .first()
    .click();
  const course = find("form details details")
    .filter({ has: find("summary").filter({ hasText: /Coursework/ }) })
    .first();
  await course.getByText("Sources, filters and limits").click();
  const minimum = course.getByLabel("Minimum course number");
  assert.equal(await minimum.inputValue(), "");
  await minimum.fill("300");
  await minimum.fill("");
  await course.getByText("Move up").click();
  await course.getByLabel("Section title").fill("Selected Studies");
  await addSection("Custom section");
  await addSection("Experience");
  await addSection("Experience");
  const roles = find("form details > details").filter({
    has: find("summary").filter({ hasText: /Experience/ }),
  });
  for (let i = 0; i < 2; i++) {
    const group = roles.nth(i);
    await group.locator("summary").first().click();
    await group.getByText("Sources, filters and limits").click();
    await group.getByLabel("Max entries").fill(String(i + 1));
    await group.getByLabel("Bullets per entry").fill("2");
  }
  await click("Create draft");
  await ready();
  assert.deepEqual(
    await find(".section > summary").evaluateAll((nodes) =>
      nodes.map((n) => n.innerText.split(" ·")[0].trim()),
    ),
    [
      "Selected Studies",
      "Education",
      "Custom section",
      "Experience",
      "Experience",
    ],
  );
  await page.getByText("Save a copy or template").click();
  await field("Name").fill("Study layout");
  await click("Save as template");
  await page.getByText("Template saved", { exact: true }).waitFor();
  await drafts();
  await template.selectOption({ label: "Study layout" });
  await page.getByText("Sections (5)", { exact: true }).click();
  for (let i = 0; i < 2; i++)
    assert.equal(
      await roles.nth(i).getByLabel("Max entries").inputValue(),
      String(i + 1),
    );
  await click("Generate from library");
  await click("Build résumé");
  await ready();
  await click("Refill");
  await button("Apply proposed changes").waitFor();
  await click("Cancel");
  assert.deepEqual(errors, []);
  console.log("Passed blank sections, saved limits and refill preview");
}

let server, app, browser, page;
let passed = false;
try {
  seed(cli, db, { cwd: dir, env });
  server = await createServer({
    server: { host: "127.0.0.1", port: 1420, strictPort: true },
  });
  await server.listen();
  app = spawn(desktop, [], { cwd: dir, env, stdio: "inherit" });
  await once(app, "spawn");
  browser = await connect(app);
  const context = browser.contexts()[0];
  page =
    context.pages()[0] ??
    (await context.waitForEvent("page", { timeout: 15000 }));
  await exercise(page);
  passed = true;
} catch (error) {
  console.error("Smoke test failed. Diagnostics in " + dir);
  if (
    page &&
    (await page
      .locator(".db")
      .getAttribute("title", { timeout: 500 })
      .catch(() => "")) === db
  ) {
    console.error(await page.locator("[role=alert], .err").allTextContents());
    await page
      .screenshot({ path: join(dir, "failure.png"), timeout: 3000 })
      .catch(() => {});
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
  if (passed)
    await rm(dir, {
      recursive: true,
      force: true,
      maxRetries: 10,
      retryDelay: 150,
    });
}
