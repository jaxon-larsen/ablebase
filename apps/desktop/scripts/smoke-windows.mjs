// Exercise the native Tauri bridge and real renderer in an isolated WebView2.
import { parseArgs } from "node:util";
import {
  apiCaller,
  installDialogQueue,
  resumeIdFromUrl,
  verifyBrowserAccess,
} from "./smoke-helpers.mjs";
import { verifyPortfolio } from "./portfolio.mjs";
import { verifyLayout, verifyPagePreview } from "./layout.mjs";
import { checkNarrowToolbar, verifyEditor, verifyRecovery } from "./editor.mjs";
import { verifySelection } from "./selection.mjs";
import { measureLibrary } from "./library-loading.mjs";
import { seed } from "../../../scripts/demo.mjs";
import { verifySavedResumes, destinationPicker } from "./saved-resumes.mjs";
import { createHash } from "node:crypto";
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { once } from "node:events";
import { existsSync, mkdirSync, mkdtempSync, readFileSync } from "node:fs";
import { rm } from "node:fs/promises";
import { join, resolve } from "node:path";
import { setTimeout as delay } from "node:timers/promises";
import { chromium } from "playwright-core";
import { createServer } from "vite";

const suites = new Map([
  ["editor", verifyEditor],
  ["layout", verifyLayout],
  ["recovery", verifyRecovery],
  ["portfolio", verifyPortfolio],
  ["preview", verifyPagePreview],
]);
const { values, positionals } = parseArgs({
  options: { suite: { type: "string" } },
  allowPositionals: true,
});
const suite = values.suite ?? positionals[0];
if (
  positionals.length > (values.suite === undefined ? 1 : 0) ||
  (suite !== undefined && suite !== "loading" && !suites.has(suite))
) {
  throw Error("Expected one smoke suite: " + [...suites.keys(), "loading"].join("|"));
}

assert.equal(
  process.platform,
  "win32",
  "Run this smoke test on Windows with WebView2.",
);
const root = resolve(import.meta.dirname, "../../..");
const head = () =>
  execFileSync("git", ["rev-parse", "HEAD"], {
    cwd: root,
    encoding: "utf8",
  }).trim();
const start = head();
console.log("Windows smoke (" + (suite ?? "full") + ") at HEAD " + start);
const bin = resolve(root, process.env.CARGO_TARGET_DIR || "target", "debug");
const cli = join(bin, "ablebase.exe");
const desktop = join(bin, "ablebase-desktop.exe");
assert.ok(
  existsSync(cli) && existsSync(desktop),
  "Build ablebase-cli and ablebase-desktop first.",
);
const scratch = join(root, "dogfood");
mkdirSync(scratch, { recursive: true });
const captures =
  process.env.ABLEBASE_SMOKE_CAPTURE === "1"
    ? mkdtempSync(join(scratch, "desktop-captures-"))
    : null;
if (captures) console.log("Captures in " + captures);
const dir = mkdtempSync(join(scratch, "desktop-smoke-"));
const db = join(dir, "demo.db");
const profile = join(dir, "webview");
const env = {
  ...process.env,
  ABLEBASE_DB: db,
  APPDATA: join(dir, "roaming"),
  LOCALAPPDATA: join(dir, "local"),
  WEBVIEW2_USER_DATA_FOLDER: profile,
  ABLEBASE_SMOKE_BROWSER_ARGS:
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
  const capture = async (name) => {
    if (captures)
      await page.screenshot({ path: join(captures, name + ".png") });
  };
  const errors = [];
  page.on("pageerror", (error) => errors.push(error.message));
  const find = (selector) => page.locator(selector);
  const button = (name) => page.getByRole("button", { name, exact: true });
  const click = (name) => button(name).click();
  const field = (name) => page.getByLabel(name, { exact: true });
  const drafts = () => find('nav a[href="/build"]').click();
  const ready = async () => {
    await button("Download").waitFor();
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
  await find(".db[title]").waitFor({ state: "attached" });
  assert.equal(
    await find(".db").getAttribute("title"),
    db,
    "Refusing to edit a different library",
  );
  await page.setViewportSize({ width: 1280, height: 840 });
  await button("New entry").waitFor();
  await page
    .getByRole("button", { name: /^Python/ })
    .first()
    .waitFor();
  await capture("library");
  const workflow = {
    page,
    db,
    dir,
    ready,
    button,
    click,
    drafts,
    experience,
    field,
    capture,
  };
  if (suite === "loading") {
    await measureLibrary(workflow);
    assert.deepEqual(errors, []);
    return;
  }
  if (suite) {
    await suites.get(suite)({
      ...workflow,
      dialogPaths: await installDialogQueue(page),
    });
    assert.deepEqual(errors, []);
    console.log("Passed Windows smoke suite: " + suite);
    return;
  }
  const libraryState = () =>
    page.evaluate(async (path) => {
      const read = async (command) => {
        const reply = await window.__TAURI_INTERNALS__.invoke("api", {
          path,
          request: { schema_version: 3, command, params: {} },
        });
        if (!reply.ok) throw Error(reply.error.message);
        return reply.result;
      };
      return [await read("entry.list"), await read("library.revisions")];
    }, db);
  await verifyBrowserAccess(page, true);
  const initial = await libraryState();
  const search = field("Search library");
  const sort = field("Sort entries");
  const menu = find("summary").filter({ has: find(".db") });
  await menu.click();
  await capture("library-menu");
  await page.keyboard.press("Escape");
  assert.ok(await menu.evaluate((el) => el === document.activeElement));
  if (await button("Use dark theme").count()) await click("Use dark theme");
  await capture("library-dark");
  await click("Use light theme");
  await page.setViewportSize({ width: 390, height: 760 });
  await page
    .getByRole("combobox", { name: "Filter by type" })
    .selectOption("experience");
  assert.equal(await find("article").count(), 2);
  await capture("library-narrow");
  assert.ok(
    await page.evaluate(
      () => document.documentElement.scrollWidth <= innerWidth,
    ),
  );
  const filterType = page.getByRole("combobox", { name: "Filter by type" });
  await filterType.selectOption("project");
  await click("New entry");
  assert.equal(await page.getByRole("combobox", { name: "Entry type" }).inputValue(), "project");
  await click("Close");
  await filterType.selectOption("");
  await page.setViewportSize({ width: 1280, height: 840 });
  await page.keyboard.press("/");
  assert.ok(await search.evaluate((el) => el === document.activeElement));
  await click("Experience");
  const latency = page.getByRole("button", { name: /^Cut dashboard/ });
  assert.equal(await latency.count(), 0);
  await search.fill("latency");
  await click("Python");
  await click("Back to Software Engineering Intern");
  assert.equal(await search.inputValue(), "latency");
  await latency.click();
  const wording = field("Edit wording");
  assert.match(await wording.inputValue(), /latency 40%/);
  await capture("edit-bullet");
  await wording.fill("Uncommitted edit");
  await click("Close");
  await page
    .getByRole("dialog", { name: "Discard unsaved changes?" })
    .getByText("Cancel")
    .click();
  assert.equal(await wording.inputValue(), "Uncommitted edit");
  await click("Close");
  await click("Continue");
  await search.fill("missing search phrase");
  await page.getByText("No matching entries").waitFor();
  await click("Clear filters");
  await sort.selectOption("name");
  assert.match(await find("article h3").first().innerText(), /Alex Rivera/);
  await sort.selectOption("date");
  assert.match(
    await find("article h3").first().innerText(),
    /Teaching Assistant/,
  );
  await sort.selectOption("preference");
  await sort.selectOption("type");
  await search.fill("pytest");
  await page
    .getByRole("button", { name: /^Software Engineering Intern/ })
    .waitFor();
  await drafts();
  await page
    .getByRole("heading", { name: /résumés/i })
    .first()
    .waitFor();
  assert.equal(
    await field("Résumé name").count(),
    0,
    "Setup opens only on request",
  );
  const newResume = page.getByRole("link", { name: "New résumé", exact: true });
  await newResume.waitFor();
  await page.getByText("No saved résumés yet.", { exact: true }).waitFor();
  await capture("resumes-empty");
  await find('nav a[href="/"]').click();
  await search.waitFor();
  assert.equal(await search.inputValue(), "pytest");
  assert.deepEqual(await libraryState(), initial);
  await page
    .getByRole("button", { name: /^Software Engineering Intern/ })
    .first()
    .click();
  await capture("edit-experience");
  const related = field("Find related entries");
  const results = find("dialog[open] .results button");
  await related.fill("a");
  assert.ok(await results.count() > 3);
  for (const width of [390, 1280]) {
    await page.setViewportSize({ width, height: 840 });
    await related.evaluate((el) => el.scrollIntoView({ block: "center" }));
    await capture("related-" + width);
    assert.ok(await results.evaluateAll((buttons) => buttons.every((b) =>
      b.scrollHeight <= b.clientHeight + 1 && b.scrollWidth <= b.clientWidth + 1,
    )), "Related entries overlap or clip");
  }
  await related.press("ArrowUp");
  assert.ok(await results.last().evaluate((el) => el === document.activeElement));
  await page.keyboard.press("Escape");
  assert.equal(await related.inputValue(), "");
  await related.fill("Mentored");
  assert.match(await results.innerText(), /Teaching Assistant/);
  await related.press("ArrowDown");
  await page.keyboard.press("Enter");
  await button("Unlink Teaching Assistant").waitFor();
  await click("Unlink Teaching Assistant");
  await click("Reset");
  await click("Continue");
  await related.fill("just a query");
  await page.getByRole("dialog").getByText("No matching entries").waitFor();
  assert.ok(await button("Reset").isDisabled());
  await click("Close");
  await field("Search library").fill("pyth");
  await page
    .getByRole("button", { name: /^Python/ })
    .first()
    .waitFor();
  for (const [width, height] of [
    [900, 600],
    [1280, 840],
  ]) {
    await page.setViewportSize({ width, height });
    await capture("search-" + width);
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
  await field("Skills").fill("Test automation");
  await click("Create “Test automation”");
  await capture("edit-entry");
  await click("Save entry");
  await page.getByText("Entry saved", { exact: true }).waitFor();
  await field("Search library").fill("Test automation");
  await page
    .getByRole("button", { name: /^Test automation/ })
    .first()
    .waitFor();

  let start = performance.now();
  await drafts();
  await newResume.click();
  await page.waitForFunction(
    () => document.querySelector(".gallery img")?.naturalWidth > 0,
  );
  await page
    .getByRole("combobox", { name: "Page target", exact: true })
    .selectOption("2");
  await click("Use Technical template");
  assert.equal(
    await button("Use Technical template").getAttribute("aria-pressed"),
    "true",
  );
  assert.equal(
    await page
      .getByRole("combobox", { name: "Page target", exact: true })
      .inputValue(),
    "2",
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
    if (width === 1280) {
      const action = await button("Start draft").boundingBox();
      assert.ok(
        action && action.y + action.height <= 760,
        "Start draft falls below the setup viewport",
      );
    }
    assert.ok(
      await page.evaluate(
        () => document.documentElement.scrollWidth <= innerWidth,
      ),
      "Template gallery overflows horizontally",
    );
  }
  await click("Choose entries myself");
  await capture("manual-setup");
  await page
    .getByRole("combobox", { name: "Page target", exact: true })
    .selectOption("custom");
  const pages = field("Pages");
  await pages.fill("");
  assert.ok(await pages.isVisible());
  assert.equal(await pages.evaluate((el) => el.validity.valueMissing), true);
  await pages.fill("4");
  await page.getByRole("combobox", { name: "Page target", exact: true })
    .selectOption({ label: "Unlimited" });
  assert.ok(await field("Require PDF to fit").isDisabled());
  await click("Start draft");
  await page.getByText("Unsaved draft", { exact: true }).waitFor();
  assert.equal(await find(".picker").count(), 0);
  await capture("manual-empty");
  await click("Add from Library");
  const checkbox = (text) => page.getByRole("checkbox", { name: text });
  const roleCheck = checkbox(/Software Engineering Intern/);
  await roleCheck.waitFor();
  assert.equal(await find(".picker input:checked").count(), 0);
  await checkbox(/Built a Python ETL/).check();
  assert.ok(await roleCheck.isChecked());
  await field("Search evidence").fill("Mentored");
  await checkbox(/Mentored 40/).check();
  await field("Search evidence").fill("");
  assert.ok(await roleCheck.isChecked());
  const applyChoices = async () => {
    await click("Preview changes");
    await button("Apply selection").waitFor();
    await click("Apply selection");
    await button("Save draft").waitFor();
  };
  await capture("manual-picking");
  await applyChoices();
  const checkSheets = async () => {
    await page.waitForFunction(() => document.querySelector(".sheets img")?.naturalWidth > 0);
    assert.ok(await find(".sheets .sheet").evaluateAll((sheets) =>
      sheets.length > 0 && sheets.every((sheet) =>
        sheet.scrollHeight <= sheet.clientHeight + 1 && sheet.clientHeight > 0,
      )), "A rendered PDF page is clipped");
  };
  await checkSheets();
  await click("Fit width");
  await checkSheets();
  await click("Use dark theme");
  await page.setViewportSize({ width: 390, height: 800 });
  await checkNarrowToolbar(page, button, { saved: false, preview: false });
  await click("Page preview");
  await checkNarrowToolbar(page, button, { saved: false, preview: true });
  await checkSheets();
  await capture("selection-narrow");
  assert.ok(
    await page.evaluate(
      () => document.documentElement.scrollWidth <= innerWidth,
    ),
  );
  await page.setViewportSize({ width: 1280, height: 840 });
  await click("Use light theme");
  await click("Add from Library");
  await roleCheck.uncheck();
  await checkbox(/Teaching Assistant/).uncheck();
  await applyChoices();
  await click("Add from Library");
  await checkbox(/Built a Python ETL/).check();
  await checkbox(/Mentored 40/).check();
  await applyChoices();
  const previewExperience = await experience();
  const firstTitle = async (title) => page.waitForFunction(
    (name) => document.querySelector(".section[open] .item .wording")?.getAttribute("aria-label") === name,
    title,
  );
  await button("Reorder Teaching Assistant").press("ArrowUp");
  await firstTitle("Teaching Assistant");
  await click("Undo");
  await firstTitle("Software Engineering Intern");
  await click("Redo");
  await firstTitle("Teaching Assistant");
  assert.ok(await previewExperience.evaluate((el) => el.open));
  await capture("selection-order");
  await click("Back to setup");
  await click("Use Professional template");
  await click("Start draft");
  await click("Add from Library");
  await roleCheck.waitFor();
  assert.ok(await roleCheck.isChecked());
  await click("Done");
  await page.getByRole("link", { name: "Cancel" }).click();
  await page.getByRole("dialog").getByText("Continue").click();
  await page.getByText("No saved résumés", { exact: false }).first().waitFor();
  await newResume.click();
  await click("Choose entries myself");
  await page.getByText("Start from a template", { exact: true }).click();
  await click("Use this section order");

  await field("Résumé name").fill("First manual draft");
  await click("Start draft");
  await experience();
  await click("Save draft");
  await ready();
  assert.ok(await find(".section").filter({ hasText: "Experience" }).first().evaluate((el) => el.open));
  await click("Contact details");
  await field("Full name").fill("Alex Rivera");
  await click("Just this résumé");
  await ready();
  await (await experience()).locator(".create-here > summary").click();
  await click("Add role");
  await field("Title").fill("Demo Assistant");
  await field("Organization").fill("Cascade");
  await field("Bullets (one per line)").fill("Built an ETL pipeline.");
  await click("Preview changes");
  await page.getByText("Unsaved preview", { exact: true }).waitFor();
  assert.equal(await button("Download").count(), 0);
  await click("Just this résumé");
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
  assert.equal(await find(".proof textarea").inputValue(), "Built an ETL pipeline.");
  await click("Discard");
  console.log(
    "Manual and both exports (ms)",
    Math.round(performance.now() - start),
  );
  const dialogPaths = await verifySavedResumes({
    page,
    db,
    dir,
    manual,
    capture,
    ready,
    experience,
    drafts,
    click,
    field,
    libraryState,
  });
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
  await newResume.click();
  await click("Build for me");
  const call = apiCaller(page, db);
  const savedIds = async () =>
    (await call("resume.list")).resumes.map((row) => row.resume_id).sort();
  const beforePreview = await savedIds();
  const posting = field("Job posting (optional)");
  await posting.fill("Python and R required");
  await click("Review skills");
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
  assert.ok(await button("Start draft").isEnabled());
  await posting.fill(
    readFileSync(join(root, "fixtures/demo/posting.txt"), "utf8"),
  );
  assert.ok(await button("Start draft").isDisabled());
  await click("Review skills");
  await click("Use Technical template");
  assert.ok(await button("Start draft").isEnabled());
  await click("Use Professional template");
  await click("Start draft");
  await button("Save draft").waitFor();
  assert.equal(await find(".picker").count(), 0);
  await experience();
  await capture("tailored-selection");
  const line = find(".sheets [data-placement]");
  const bulletId = await line.evaluateAll((buttons) =>
    buttons.find((b) => /^pick-\d+-\d+-\d+$/.test(b.dataset.placement))?.dataset.placement,
  );
  assert.ok(bulletId);
  const bulletHit = find('.sheets [data-placement="' + bulletId + '"]').first();
  const prompt = page.getByRole("dialog", { name: "Save this draft to start editing?" });
  await bulletHit.click();
  await prompt.getByRole("button", { name: "Cancel" }).click();
  await page.getByText("Unsaved draft", { exact: true }).waitFor();
  assert.deepEqual(await savedIds(), beforePreview, "Cancel created a draft");
  await bulletHit.click();
  await prompt.getByRole("button", { name: "Save draft and edit" }).click();
  const activeLine = find('.proof textarea[data-placement="' + bulletId + '"]');
  await activeLine.waitFor();
  assert.ok(await activeLine.evaluate((el) => el === document.activeElement));
  const createdId = resumeIdFromUrl(page);
  assert.ok(!beforePreview.includes(createdId));
  assert.deepEqual(
    await savedIds(),
    [...beforePreview, createdId].sort(),
    "Confirmation must create only the draft opened for editing",
  );
  await click("Discard");
  await ready();
  assert.ok(await find(".section").filter({ hasText: "Experience" }).first().evaluate((el) => el.open));
  await capture("tailored-editor");
  await click("Layout");
  await page.getByText("Paper, type and spacing", { exact: true }).click();
  const paper = page.getByRole("combobox", { name: "Paper size", exact: true });
  assert.equal(await paper.inputValue(), "us-letter");
  assert.ok(await field("Show GPA").isChecked());
  await field("Design name").fill("A4 application");
  await paper.selectOption("a4");
  await field("Show GPA").uncheck();
  await field("Show project type").check();
  await field("Body text size (pt)").fill("10");
  await click("Save layout");
  await ready();
  await click("Layout");
  await page.getByText("Paper, type and spacing", { exact: true }).click();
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
  await click("Just this résumé");
  await ready();
  await experience();
  await section.locator(".item .actions > summary").first().click();
  await section.getByText("Save to library", { exact: true }).first().click();
  await page.getByRole("heading", { name: "Apply to Library" }).waitFor();
  await click("Preview library change");
  await page
    .locator(".review")
    .getByText("Updated role", { exact: true })
    .waitFor();
  await click("Confirm library change");
  await ready();
  assert.equal(await exportBoth(), tailored);
  console.log(
    "Shared correction and both exports (ms)",
    Math.round(performance.now() - start),
  );
  await drafts();
  await newResume.click();
  await click("Build for me");
  await click("Start draft");
  await click("Save draft");
  await ready();
  await experience();
  await button("Updated role").waitFor();
  await verifySelection({
    page,
    db,
    ready,
    button,
    click,
    checkbox,
    drafts,
    experience,
    field,
  });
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
      window.__TAURI_INTERNALS__.invoke("open_db", { path, create: false, includeEntries: true }),
    join(dir, "missing.db"),
  );
  assert.equal(result.ok, false);
  assert.equal(await find(".db").getAttribute("title"), db);
  await menu.click();
  await find('a[href="/settings"]').click();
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
  await newResume.click();
  await click("Choose entries myself");
  await click("Use Blank template");
  await page.getByText("Start from a template", { exact: true }).click();
  await click("Use this section order");
  await page.getByText("Customize sections", { exact: true }).click();
  const targetSelect = page.getByRole("combobox", {
    name: "Page target",
    exact: true,
  });
  await targetSelect.selectOption("1");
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
  await course.getByText("Selection rules").click();
  await course.getByText("Entry types · Coursework", { exact: true }).click();
  const coursework = course.getByRole("checkbox", { name: "Coursework" });
  assert.ok(await coursework.isChecked());
  const minimum = course.getByLabel("Minimum course number");
  assert.equal(await minimum.inputValue(), "");
  await minimum.fill("300");
  await coursework.uncheck();
  assert.equal(await minimum.count(), 0);
  await coursework.check();
  assert.equal(await minimum.inputValue(), "");
  await course.getByText("Entry types · Coursework", { exact: true }).click();
  await button("Reorder Coursework").press("ArrowUp");
  await course.getByLabel("Section title").fill("Selected Studies");
  await addSection("Custom section");
  await addSection("Experience");
  await addSection("Experience");
  const roles = find("form .rule > details").filter({
    has: find("summary").filter({ hasText: /Experience/ }),
  });
  for (let i = 0; i < 2; i++) {
    const group = roles.nth(i);
    await group.locator("summary").first().click();
    await group.getByText("Selection rules").click();
    await group.getByLabel("Max entries").fill(String(i + 1));
    await group.getByLabel("Bullets per entry").fill("2");
  }
  await click("Start draft");
  await click("Save draft");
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
  const firstSection = (title) => page.waitForFunction(
    (title) => document.querySelector(".section > summary")?.textContent.trim() === title,
    title,
  );
  await button("Reorder Education").press("ArrowUp");
  await firstSection("Education");
  await ready();
  assert.ok(await button("Reorder Education").evaluate((el) => el === document.activeElement));
  await click("Undo");
  await firstSection("Selected Studies");
  await ready();
  await click("Résumé actions");
  await page.getByText("Save a copy or template").click();
  await field("Name").fill("Study layout");
  await click("Save as template");
  await page.getByText("Template saved", { exact: true }).waitFor();
  await drafts();
  await newResume.click();
  await click("Use Study layout template");
  await page.getByText("Start from a template", { exact: true }).click();
  await targetSelect.selectOption("2");
  await click("Use this section order");
  assert.equal(await targetSelect.inputValue(), "2");
  for (const value of ["2", "0"]) {
    await targetSelect.selectOption("custom");
    await field("Pages").fill(value);
    await click("Use this page target");
    assert.equal(await targetSelect.inputValue(), "1");
    assert.equal(await field("Pages").count(), 0);
  }
  for (let i = 0; i < 2; i++)
    assert.equal(
      await roles.nth(i).getByLabel("Max entries").inputValue(),
      String(i + 1),
    );
  await click("Build for me");
  await click("Start draft");
  await click("Save draft");
  await ready();
  await page.getByText("Content suggestions", { exact: true }).click();
  await click("Suggest additions");
  await button("Apply proposed changes").waitFor();
  await click("Cancel");
  await drafts();
  await newResume.click();
  await click("Choose entries myself");
  await click("Start draft");
  await click("Save draft");
  await ready();
  assert.equal(await find(".section > summary").count(), 0);
  // Custom records have no built-in type descriptor. Exercise them last so
  // the saved résumé assertions still run against the standard demo.
  const custom = await page.evaluate(
    (path) =>
      window.__TAURI_INTERNALS__.invoke("api", {
        path,
        request: {
          schema_version: 3,
          command: "entry.create",
          params: {
            kind: "research",
            title: "Water survey",
            tags: ["hydrology"],
            fields: [{ label: "Lab", value: "North" }],
            exclude: true,
          },
        },
      }),
    db,
  );
  assert.ok(custom.ok, JSON.stringify(custom.error));
  const [prior] = await libraryState();
  const priorRecord = prior.entries.find(
    (e) => e.id === custom.result.entry_id,
  );
  // write_entry materializes the generation fallback when no portfolio flag is supplied.
  assert.equal(priorRecord.data.exclude_from_portfolio, true);
  await find('nav a[href="/"]').click();
  await search.fill("");
  await page.getByRole("button", { name: /^research 1/i }).click();
  await page.getByText("More filters", { exact: true }).click();
  await page
    .getByRole("combobox", { name: "Tag", exact: true })
    .selectOption("hydrology");
  await page
    .getByRole("combobox", { name: "Show", exact: true })
    .selectOption("generation");
  assert.equal(await find("article").count(), 1);
  await page.getByRole("button", { name: /^Water survey/ }).click();
  assert.equal(await field("Value").inputValue(), "North");
  await field("Title").fill("Water survey report");
  await page.getByText("Résumé preferences", { exact: true }).click();
  const preference = page.getByRole("combobox", { name: "Résumé preference" });
  assert.equal(await preference.inputValue(), "0");
  await preference.selectOption("-1");
  const dialog = page.getByRole("dialog");
  await dialog.getByRole("button", { name: "Add bullet", exact: true }).click();
  await field("Bullet 1").fill(
    "Mapped three river basins.\nMeasured water quality.\nPublished a report.",
  );
  assert.equal(await field("Bullet 3").inputValue(), "Published a report.");
  await field("Skills").fill("Python");
  await dialog.getByRole("button", { name: "Python", exact: true }).click();
  await field("Skills").fill("Test automation");
  await dialog
    .getByRole("button", { name: "Test automation", exact: true })
    .click();
  await click("Add field");
  await click("Link");
  const destination = page.getByRole("combobox", { name: "Show in" });
  assert.equal(await destination.last().inputValue(), "library");
  await field("Link label").fill("Methods");
  await field("Web address").fill("bad address");
  await click("Save entry");
  await dialog.getByRole("alert").waitFor();
  assert.equal(await field("Bullet 2").inputValue(), "Measured water quality.");
  await field("Web address").fill("https://example.org/research");
  await destination.last().selectOption("resume");
  await click("Add field");
  await click("Text");
  await field("Text label").last().fill("Team size");
  await field("Value").last().fill("6");
  await capture("edit-fields");
  await click("Save entry");
  await dialog.waitFor({ state: "hidden" });
  const [after] = await libraryState();
  const report = after.entries.find((e) => e.id === custom.result.entry_id);
  assert.equal(report.data.sort_hint, -1);
  assert.equal(report.data.exclude, true);
  assert.equal(
    report.data.exclude_from_portfolio,
    priorRecord.data.exclude_from_portfolio,
  );
  assert.equal(report.bullets.length, 3);
  assert.equal(
    after.links.filter((l) => [l.from_id, l.to_id].includes(report.id)).length,
    2,
  );
  assert.equal(report.fields[0].value, "North");
  assert.equal(report.fields[1].destination, "resume");
  assert.equal(report.fields[2].content, "6");
  assert.equal(report.fields[2].destination, "library");
  await page.getByRole("button", { name: /^Water survey report/ }).click();
  await page.setViewportSize({ width: 390, height: 760 });
  await capture("edit-narrow");
  assert.ok(await dialog.evaluate((el) => el.scrollWidth <= el.clientWidth));
  await page.setViewportSize({ width: 1280, height: 840 });
  await click("Close");
  await click("Use dark theme");
  await page.getByRole("button", { name: /^Water survey report/ }).click();
  await capture("edit-dark");
  await click("Unlink Python");
  await click("Save entry");
  await dialog.waitFor({ state: "hidden" });
  assert.equal(
    (await libraryState())[0].links.filter((l) =>
      [l.from_id, l.to_id].includes(report.id),
    ).length,
    1,
  );
  await page.getByRole("button", { name: /^Measured water quality/ }).click();
  await field("Edit wording").fill("Measured water quality weekly.");
  await field("Exclude from automatic drafts").check();
  await click("Save bullet");
  await dialog.waitFor({ state: "hidden" });
  const updated = (await libraryState())[0].entries.find(
    (e) => e.id === report.id,
  );
  assert.equal(updated.bullets[1].text, "Measured water quality weekly.");
  assert.equal(updated.bullets[1].exclude, true);
  assert.equal(updated.bullets[1].exclude_from_portfolio, false);
  assert.equal(updated.bullets[1].id, report.bullets[1].id);
  assert.deepEqual(updated.fields, report.fields);
  await click("Use light theme");
  await click("New entry");
  assert.equal(await field("Custom type").inputValue(), "research");
  await field("Custom type").fill("other");
  await click("Reset");
  await click("Continue");
  assert.equal(await field("Custom type").inputValue(), "research");
  await page
    .getByRole("combobox", { name: "Entry type" })
    .selectOption("project");
  await field("Name").fill("Transit ridership");
  await click("Add field");
  await click("Text");
  await field("Text label").fill("Team size");
  await field("Value").fill("6");
  await destination.selectOption("both");
  await page.getByText("Résumé preferences", { exact: true }).click();
  await preference.selectOption("1");
  await page.getByText("Private notes", { exact: true }).click();
  await field("Private notes").fill("Internal planning notes");
  await page.getByText("Portfolio description", { exact: true }).click();
  await field("Portfolio description").fill("Interactive maps for commuters.");
  const publish = field("Show this entry in portfolio");
  await publish.uncheck();
  const hiddenField = dialog.getByText("Hidden from the portfolio while this entry is off.");
  assert.ok(await hiddenField.isVisible());
  assert.equal(await field("Portfolio description").inputValue(), "Interactive maps for commuters.");
  await publish.check();
  assert.equal(await hiddenField.count(), 0);
  await dialog.locator("footer").scrollIntoViewIfNeeded();
  await capture("publication");
  await click("Save entry");
  await dialog.waitFor({ state: "hidden" });
  const project = (await libraryState())[0].entries.find(
    (e) => e.data.name === "Transit ridership",
  );
  assert.equal(project.data.notes, "Internal planning notes");
  assert.equal(project.data.sort_hint, 1);
  assert.equal(project.fields[0].destination, "both");
  assert.equal(project.fields[0].content, "6");
  assert.equal(project.description, "Interactive maps for commuters.");
  assert.equal(project.data.exclude_from_portfolio, false);
  await menu.click();
  await find('header a[href="/history"]').click();
  await page.getByRole("heading", { name: "Change history" }).waitFor();
  await find("#history .row").filter({ hasText: "Transit ridership" }).first().waitFor();
  await capture("history");
  const review = find('#history [data-action="entry_update"]')
    .getByRole("button", { name: "Review revert" }).first();
  await review.click();
  await page.getByRole("dialog").getByRole("button", { name: "Apply revert" }).waitFor();
  await page.getByRole("dialog").getByRole("button", { name: "Cancel" }).click();
  assert.equal(
    await find('#history [data-action="create"]')
      .getByRole("button", { name: "Review revert" })
      .count(),
    0,
  );
  await menu.click();
  await find('header a[href="/settings#restore"]').click();
  await find("#restore[open]").waitFor();
  await find('nav a[href="/"]').click();
  await page.getByRole("combobox", { name: "Tag", exact: true }).waitFor();
  assert.equal(
    await page.getByRole("combobox", { name: "Tag", exact: true }).inputValue(),
    "hydrology",
  );
  assert.equal(await find("article").count(), 1);
  await click("Clear filters");
  // A public description can change in a second client while the form is open.
  await page.locator('[id="record-' + project.id + '"] .title').click();
  await page.getByText("Résumé preferences", { exact: true }).click();
  await field("Portfolio description").fill("Draft text");
  const concurrent = await page.evaluate(
    ({ path, entry_id }) => window.__TAURI_INTERNALS__.invoke("api", {
      path,
      request: {
        schema_version: 3,
        command: "entry.update",
        params: { entry_id, description: "New public text" },
      },
    }),
    { path: db, entry_id: project.id },
  );
  assert.ok(concurrent.ok, JSON.stringify(concurrent.error));
  await click("Save entry");
  await dialog.getByRole("alert").filter({ hasText: /description changed/i }).waitFor();
  assert.equal(await field("Portfolio description").inputValue(), "Draft text");
  assert.equal(
    (await libraryState())[0].entries.find((e) => e.id === project.id).description,
    "New public text",
  );
  await click("Close");
  await click("Continue");
  const editReport = page.locator('[id="record-' + report.id + '"] .title');
  await editReport.click();
  await field("Title").fill("Not saved");
  await click("Reset");
  await click("Continue");
  assert.equal(await field("Title").inputValue(), "Water survey report");
  await field("Find related entries").fill("Transit ridership");
  await dialog.getByRole("button", { name: /^Transit ridership/ }).click();
  await click("Save entry");
  await dialog.waitFor({ state: "hidden" });
  await editReport.click();
  await click("Delete entry");
  await page.getByRole("dialog", { name: /2 links, 3 bullets/ }).waitFor();
  await click("Continue");
  await dialog.waitFor({ state: "hidden" });
  assert.ok(!(await libraryState())[0].entries.some((e) => e.id === report.id));
  await verifyLibraryForms(page, initial[0].kinds, libraryState, capture);
  console.log(
    "Passed Library browsing, selection, editor guards and shell navigation",
  );
  for (const verify of suites.values())
    await verify({ ...workflow, dialogPaths });
  assert.deepEqual(errors, []);
  console.log("Passed blank sections, saved limits and refill preview");
}

async function verifyLibraryForms(page, kinds, libraryState, capture) {
  assert.equal(kinds.flatMap((k) => k.fields).length, 63);
  const write = async (command, params) => {
    const response = await page.evaluate(
      ({ path, command, params }) =>
        window.__TAURI_INTERNALS__.invoke("api", {
          path,
          request: { schema_version: 3, command, params },
        }),
      { path: db, command, params },
    );
    assert.ok(response.ok, JSON.stringify(response.error));
    return response.result.entry_id;
  };
  const ids = [];
  for (const { kind, fields } of kinds) {
    const profile = kind === "profile";
    const data = profile
      ? { entry_id: "profile", links: {} }
      : {
          kind,
          sort_hint: -42,
          exclude: true,
          exclude_from_portfolio: false,
          keywords: ["one, two"],
          fields: [
            { label: "Team", value: "North" },
            { label: "Team", value: "East" },
          ],
        };
    for (const { name } of fields) {
      if (["url", "github", "website", "linkedin"].includes(name)) {
        (profile ? data.links : data)[name] = "https://example.org/" + name;
      } else {
        data[name] =
          {
            skill_kind: "tool",
            aliases: ["Twin", "Helper"],
            needs_context: ["Data"],
            years: 2.5,
            coauthors: ["Rivera, A.", "Ng, S."],
            gpa: "3.85 / 4.00",
            start_date: "2024-01",
            end_date: "present",
          }[name] ?? "Example " + kind + " " + name;
      }
    }
    if (kind === "skill") data.case_sensitive = true;
    ids.push(await write(profile ? "entry.update" : "entry.create", data));
  }
  await write("entry.create", {
    kind: "skill",
    name: "Other skill",
    aliases: ["Twin"],
  });
  const [initial] = await libraryState();
  await page.reload();
  const dialog = page.getByRole("dialog");
  for (const id of ids) {
    const original = initial.entries.find((e) => e.id === id);
    await page.locator('[id="record-' + id + '"] .title').click();
    const profile = id === "profile";
    if (original.preset === "skill")
      assert.equal(
        await dialog.getByLabel("Match exact case").isChecked(),
        true,
      );
    if (original.preset === "experience") {
      const skill = dialog.getByLabel("Skills", { exact: true });
      await skill.fill("Twin");
      await dialog.getByText("Choose which skill you mean.").waitFor();
      await dialog.getByRole("button", { name: /^Example skill name/ }).click();
    }
    if (profile) {
      assert.equal(
        await dialog.getByLabel("Web address").count(),
        Object.keys(original.data.links).length,
      );
      await capture("edit-profile");
    }
    await dialog
      .getByLabel(profile ? "Phone" : "Tags", { exact: true })
      .fill(profile ? "555-0112" : "checked");
    await dialog.getByRole("button", { name: "Save entry" }).click();
    await dialog.waitFor({ state: "hidden" });
    const [state] = await libraryState();
    const updated = state.entries.find((e) => e.id === id);
    const expected = {
      ...original.data,
      updated_at: updated.data.updated_at,
      ...(profile ? { phone: "555-0112" } : { tags: ["checked"] }),
    };
    assert.deepEqual(updated.data, expected, original.preset);
    assert.deepEqual(updated.fields, original.fields);
    if (original.preset === "experience") {
      const skill = initial.entries.find(
        (e) => e.data.name === "Example skill name",
      );
      assert.ok(
        state.links.some(
          (l) =>
            [l.from_id, l.to_id].includes(id) &&
            [l.from_id, l.to_id].includes(skill.id),
        ),
      );
    }
  }
  console.log(
    "Passed unrelated edits across 63 Library fields and ambiguous alias selection",
  );
}

let server, app, browser, page;
let passed = false;
try {
  seed(cli, db, { cwd: dir, env });
  server = await createServer({
    plugins: [destinationPicker],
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
  assert.equal(
    head(),
    start,
    "HEAD changed during the smoke run. Review and rerun.",
  );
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
