import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";

import {
  apiCaller,
  assertNoHorizontalOverflow,
  installDialogQueue,
  resumeIdFromUrl,
  verifyBrowserAccess,
} from "./smoke-helpers.mjs";

// Substitute just the native save dialog in this isolated smoke server. Both
// download controls still use the real Tauri dispatcher, renderer and receipts.
export const destinationPicker = {
  name: "smoke-save-dialog",
  enforce: "pre",
  resolveId(source, importer) {
    if (
      source === "@tauri-apps/plugin-dialog" &&
      (importer?.endsWith("/download.svelte.ts") ||
        importer?.endsWith("/PortfolioPreview.svelte"))
    )
      return "\0smoke-save";
  },
  load(id) {
    if (id === "\0smoke-save")
      return "export const save = options => window.chooseTestPath(options)";
  },
};

export async function verifySavedResumes({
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
}) {
  const call = apiCaller(page, db);

  const labels = [
    "Data Engineer · Westbridge",
    "Civic Lab · Analytics",
    "Platform Engineer",
    "Research assistant",
    "Software engineering · General",
    "Infrastructure · Cascade",
    "Data analyst · Northwind",
    "Graduate fellowship",
    "Systems internship",
    "Teaching assistant",
    "Transit Lab · Summer",
  ];
  const before = await libraryState();
  const original = await call("resume.get", { resume_id: manual });
  for (const label of labels)
    await call("resume.duplicate", { resume_id: manual, label });
  const all = (await call("resume.list")).resumes;
  assert.equal(all.length, 12);
  const list = page.getByRole("list", { name: "Saved résumés" });
  const names = list.locator("a span");
  const search = field("Search résumés");
  const sort = page.getByRole("combobox", { name: "Sort résumés" });
  const row = (name) =>
    list.getByRole("link", {
      name: new RegExp("^" + name.replace(/[.*+?^$()|[\]{}\\]/g, "\\$&")),
    });
  const options = (name) =>
    list.getByRole("button", { name: "Options for " + name, exact: true });
  await drafts();
  await list.waitFor();
  assert.deepEqual(
    await names.allTextContents(),
    all.map((r) => r.label),
  );
  await verifyBrowserAccess(page, false);
  await capture("resumes");
  await sort.selectOption("name");
  assert.deepEqual(
    await names.allTextContents(),
    [...labels, original.label].sort((a, b) => a.localeCompare(b)),
  );
  await sort.selectOption("created");
  const created = all
    .slice()
    .sort((a, b) => b.created_at.localeCompare(a.created_at));
  assert.deepEqual(
    await names.allTextContents(),
    created.map((r) => r.label),
  );
  assert.deepEqual(
    await list
      .locator("time")
      .evaluateAll((els) => els.map((el) => el.dateTime)),
    created.map((r) => r.created_at),
  );
  await page.keyboard.press("/");
  assert.ok(await search.evaluate((el) => el === document.activeElement));
  await search.fill("no such draft");
  await click("Clear search");
  await sort.selectOption("name");
  await search.fill("west engineer");
  assert.deepEqual(await names.allTextContents(), [labels[0]]);
  await search.fill("");
  await page.setViewportSize({ width: 390, height: 760 });
  await click("Use dark theme");
  await options(labels[0]).click();
  await page.getByRole("button", { name: "Rename", exact: true }).waitFor();
  await capture("resumes-narrow");
  await assertNoHorizontalOverflow(page);
  await page.keyboard.press("Escape");
  assert.ok(
    await options(labels[0]).evaluate((el) => el === document.activeElement),
  );
  await click("Use light theme");
  await page.setViewportSize({ width: 1280, height: 840 });
  await options(labels[0]).click();
  await capture("resumes-menu");
  await click("Rename");
  const renamed = "Data Engineer · Westbridge Labs";
  await field("Résumé name").fill(renamed);
  await click("Save name");
  await row(renamed).waitFor();
  const sourceId = all.find((r) => r.label === labels[0]).resume_id;
  const source = await call("resume.get", { resume_id: sourceId });
  assert.equal(source.revision, 2);
  assert.deepEqual(source.document, original.document);
  await search.fill("westbridge");
  await options(renamed).click();
  await click("Duplicate");
  const copy = "Westbridge · Backend";
  await field("Résumé name").fill(copy);
  await click("Create copy");
  await ready();
  const resume_id = resumeIdFromUrl(page);
  assert.notEqual(resume_id, sourceId);
  const duplicate = await call("resume.get", { resume_id });
  assert.equal(duplicate.label, copy);
  assert.equal(duplicate.revision, 1);
  assert.deepEqual(duplicate.document, source.document);
  await experience();
  await click("Demo Assistant");
  await field("Title").fill("Backend Engineer");
  await click("Just this résumé");
  await page.getByText("Revision 2", { exact: true }).waitFor();
  await ready();
  assert.deepEqual(await call("resume.get", { resume_id: sourceId }), source);

  const receipts = async () =>
    (await call("resume.exports", { resume_id })).exports;
  const editorPdf = join(dir, "editor.pdf"),
    rowPdf = join(dir, "row.pdf"),
    rowWord = join(dir, "row.docx");
  const dialogPaths = await installDialogQueue(page, [
    null,
    editorPdf,
    rowPdf,
    rowWord,
  ]);
  const { suggested } = dialogPaths;
  await click("Download");
  await click("PDF");
  await dialogPaths.waitForCall(1);
  await page.getByRole("button", { name: "Download", exact: true }).waitFor({ state: "visible" });
  await page.waitForFunction(
    () =>
      [...document.querySelectorAll("button")].find(
        (b) => b.textContent?.trim() === "Download",
      )?.disabled === false,
  );
  assert.equal(suggested.length, 1);
  assert.deepEqual(await receipts(), []);
  await click("Download");
  await click("PDF");
  await page.getByRole("status").filter({ hasText: editorPdf }).waitFor();
  await page.getByText("Export receipts (1)", { exact: true }).waitFor();
  await drafts();
  await list.waitFor();
  assert.equal(await search.inputValue(), "westbridge");
  assert.equal(await sort.inputValue(), "name");
  await options(copy).click();
  await click("PDF");
  await page.getByRole("status").filter({ hasText: rowPdf }).waitFor();
  await options(copy).click();
  await click("Word");
  await page.getByRole("button", { name: "Open in default app" }).waitFor();
  assert.deepEqual(
    suggested,
    ["pdf", "pdf", "pdf", "docx"].map((ext) => copy + "." + ext),
  );
  const exported = await receipts();
  assert.equal(exported.length, 3);
  for (const receipt of exported) {
    assert.equal(receipt.revision, 2);
    assert.equal(
      receipt.sha256,
      createHash("sha256").update(readFileSync(receipt.path)).digest("hex"),
    );
  }
  const extract = (path) =>
    spawnSync("pdftotext", [path, "-"], { encoding: "utf8" });
  const pdf = extract(editorPdf);
  if (pdf.error?.code === "ENOENT")
    console.log("pdftotext unavailable, skipping PDF extraction");
  else {
    assert.equal(pdf.status, 0, pdf.stderr);
    assert.match(pdf.stdout, /Backend Engineer/);
    assert.equal(extract(rowPdf).stdout, pdf.stdout);
  }
  await options(copy).click();
  await click("Delete");
  await click("Cancel");
  assert.equal((await receipts()).length, 3);
  await options(copy).click();
  await click("Delete");
  await click("Delete résumé");
  await row(copy).waitFor({ state: "detached" });
  assert.equal((await call("resume.list")).resumes.length, 12);
  assert.deepEqual(await libraryState(), before);
  for (const receipt of exported)
    assert.equal(
      receipt.sha256,
      createHash("sha256").update(readFileSync(receipt.path)).digest("hex"),
    );
  await search.fill("");
  await row(original.label).click();
  await ready();
  console.log(
    "Passed saved résumé browsing, independent copy, PDF and Word downloads, cancellation and deletion",
  );
  return dialogPaths;
}
