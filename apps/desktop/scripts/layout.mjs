import assert from "node:assert/strict";
import { join } from "node:path";

import { apiCaller, assertNoHorizontalOverflow } from "./smoke-helpers.mjs";

// Use enough content to exercise scrolling without relying on exact pagination.
export async function verifyPagePreview({ page, db, drafts, click, button, ready, capture }) {
  const call = apiCaller(page, db);
  const { resume_id } = await call("resume.create", { label: "A4 sample" });
  await call("resume.edit", {
    resume_id,
    expected_revision: 1,
    edits: [{ op: "set_style", style: { paper_size: "a4" } }],
  });
  await call("template.save", { name: "Paper A4", resume_id });
  for (let i = 1; i <= 30; i++) {
    await call("entry.create", {
      kind: "experience",
      title: "Data project " + i,
      organization: "Example",
      changes: {
        bullets: [
          { text: "Built a reporting dashboard for passenger counts by rail and bus route." },
          { text: "Taught analysts how to read station reports and report availability changes." },
        ],
      },
    });
  }
  await page.setViewportSize({ width: 1280, height: 760 });
  await drafts();
  await page.locator("#new-resume").click();
  await click("Use Paper A4 template");
  await page.getByRole("combobox", { name: "Page target", exact: true })
    .selectOption({ label: "Unlimited" });
  await click("Start draft");
  await button("Save draft").waitFor();
  await page.waitForFunction(() => {
    const images = [...document.querySelectorAll(".sheets img")];
    return images.length > 0 && images.every((img) => img.naturalWidth);
  });
  const sheets = page.locator(".sheets");
  const count = await sheets.locator(".sheet").count();
  assert.ok(count >= 3, "A4 fixture must fill at least three pages");
  // Reuse the same selection so the tighter target cannot repack it to one page.
  await click("Back to setup");
  const target = page.getByRole("combobox", { name: "Page target", exact: true });
  await target.selectOption("1");
  await page.getByLabel("Require PDF to fit").check();
  await click("Start draft");
  await button("Save draft").waitFor();
  await page.setViewportSize({ width: 390, height: 760 });
  assert.ok(await button("Save draft").isDisabled());
  assert.ok(await button("Change target").isVisible(), "Show why saving is blocked in the outline");
  await click("Page preview");
  await click("Change target");
  await target.selectOption("0");
  await click("Start draft");
  await button("Save draft").waitFor();
  assert.ok(await button("Save draft").isEnabled());
  assert.equal(await sheets.locator(".sheet").count(), count);
  for (const [width, height] of [[390, 760], [900, 600], [1280, 760]]) {
    await page.setViewportSize({ width, height });
    if (width === 390) await click("Page preview");
    for (const mode of ["Fit page", "Fit width"]) {
      await click(mode);
      await assertNoHorizontalOverflow(page);
      const metrics = await sheets.evaluate((container) => {
        container.scrollTop = container.scrollHeight;
        const bounds = container.getBoundingClientRect();
        return {
          bottom: container.lastElementChild.getBoundingClientRect().bottom - bounds.bottom,
          height: container.clientHeight,
          width: container.clientWidth,
          pages: [...container.querySelectorAll(".sheet")].map((sheet) => {
            const image = sheet.querySelector("img");
            return {
              width: image.clientWidth,
              height: image.clientHeight,
              clipped: sheet.scrollHeight - sheet.clientHeight,
            };
          }),
        };
      });
      const context = width + "px " + mode;
      assert.equal(metrics.pages.length, count);
      assert.ok(metrics.bottom <= 1, context + " cannot reach the final margin");
      for (const sheet of metrics.pages) {
        assert.ok(sheet.width > 0 && sheet.clipped <= 1, context + " clips a page");
        assert.ok(Math.abs(sheet.height / sheet.width - 297 / 210) < 0.01, context);
        if (mode === "Fit page") assert.ok(sheet.height <= metrics.height, context);
        else assert.ok(sheet.width >= metrics.width * 0.9, context);
      }
      await capture("a4-" + width + "-" + mode.replace(" ", "-"));
    }
  }
  await click("Save draft");
  await ready();
  assert.equal(await button("Fit width").getAttribute("aria-pressed"), "true");
  const saved = page.locator(".proof .sheet");
  assert.equal(await saved.count(), count);
  const last = await saved.last().boundingBox();
  assert.ok(last && last.y < page.viewportSize().height && last.y + last.height > 0,
    "Saving from the last page should keep it in view");
  console.log("Passed multi-page A4 sizing, scrolling and first-save position");
}

export async function verifyLayout({
  dialogPaths,
  page,
  db,
  dir,
  ready,
  button,
  click,
  drafts,
  field,
  capture,
}) {
  const call = apiCaller(page, db);
  const open = async (label) => {
    await drafts();
    await field("Search résumés").fill(label);
    await page.getByRole("link", { name: new RegExp(label) }).click();
    await ready();
  };
  const checkWidth = () => assertNoHorizontalOverflow(page);
  const label = "Operations analyst";
  const d = await call("resume.build", {
    label,
    page_target: 1,
    template_id: "professional",
  });
  const read = async (id) =>
    (await call("resume.get", { resume_id: id })).document;
  const before = await read(d.resume_id);
  await open(label);
  await capture("layout-editor");
  await click("Style");
  await button("Preview Classic style").waitFor();
  await click("Preview Classic style");
  await button("Apply style").waitFor();
  await page.getByText("Unsaved preview", { exact: true }).waitFor();
  await page.waitForFunction(
    () =>
      [...document.querySelectorAll(".gallery img")].filter(
        (el) => el.naturalWidth,
      ).length >= 5,
  );
  await capture("layout-style");
  await click("Cancel");
  await page.getByRole("dialog", { name: "Discard unsaved changes?" })
    .getByRole("button", { name: "Continue" }).click();
  await ready();
  assert.deepEqual(await read(d.resume_id), before);
  await click("Style");
  await click("Preview Classic style");
  await click("Apply style");
  await ready();
  const styled = await read(d.resume_id);
  assert.equal(styled.style.name, "Classic");
  assert.deepEqual({ ...styled, style: before.style }, before);
  await page.keyboard.press("Control+z");
  await page.getByText("Revision 3", { exact: true }).waitFor();
  await ready();
  assert.deepEqual(await read(d.resume_id), before);
  await click("Use dark theme");
  await click("Layout");
  await page.getByText("Paper, type and spacing", { exact: true }).click();
  await field("Body text size (pt)").fill("12");
  await click("Preview changes");
  await page.getByText("Unsaved preview", { exact: true }).waitFor();
  await page.locator(".editor fieldset").evaluate((el) => (el.scrollTop = 0));
  await page.evaluate(() => window.scrollTo(0, 0));
  await capture("layout-dark");
  await field("Body text size (pt)").fill("11");
  await page
    .getByText("Unsaved preview", { exact: true })
    .waitFor({ state: "hidden" });
  await click("Cancel");
  await page.getByRole("dialog", { name: "Discard unsaved changes?" })
    .getByRole("button", { name: "Continue" }).click();
  await ready();
  await click("Use light theme");
  assert.deepEqual(await read(d.resume_id), before);
  const title = "Budget review";
  const { resume_id } = await call("resume.create", {
    label: title,
    page_target: 1,
    strict_fit: true,
    sections: [{ id: "work", title: "Experience" }],
  });
  await call("resume.edit", {
    resume_id,
    expected_revision: 1,
    edits: [
      { op: "set_style", style: { margin: 100, size: 11, leading: 6 } },
      {
        op: "add_placement",
        section_id: "work",
        placement: {
          kind: "paragraph",
          id: "items",
          fields: {
            text: Array.from(
              { length: 46 },
              (_, i) => "Operations report " + (i + 1),
            ).join("\n"),
          },
        },
      },
    ],
  });
  const original = await read(resume_id);
  const receipts = async () =>
    (await call("resume.exports", { resume_id })).exports;
  await open(title);
  const destinations = dialogPaths.suggested;
  destinations.length = 0;
  dialogPaths.choices.push(
    join(dir, "strict.docx"),
    join(dir, "fits.pdf"),
    join(dir, "overflow.pdf"),
  );
  await click("Download");
  await click("PDF");
  await button("Fit to target").waitFor();
  assert.equal(destinations.length, 0);
  assert.equal((await receipts()).length, 0);
  await click("Fit to target");
  await button("Apply fit").waitFor();
  await capture("layout-fit");
  assert.deepEqual(await read(resume_id), original);
  await click("Cancel");
  await page.getByRole("dialog", { name: "Discard unsaved changes?" })
    .getByRole("button", { name: "Continue" }).click();
  await ready();
  assert.deepEqual(await read(resume_id), original);
  await click("Download");
  await click("Word");
  await button("Open in default app").waitFor();
  assert.equal((await receipts()).length, 1);
  await drafts();
  await click("Options for " + title);
  await click("PDF");
  await button("Fit to target").waitFor();
  assert.deepEqual(destinations, [title + ".docx"]);
  await page.setViewportSize({ width: 390, height: 760 });
  await checkWidth();
  await capture("layout-narrow");
  await click("Preview changes");
  await page.getByText("Unsaved preview", { exact: true }).waitFor({state:"attached"});
  await click("Page preview");
  await page.locator(".proof img").first().waitFor();
  await checkWidth();
  await click("Layout");
  await button("Fit to target").waitFor();
  await page.setViewportSize({ width: 1280, height: 840 });
  await click("Fit to target");
  await click("Apply fit");
  await ready();
  const fitted = await read(resume_id);
  assert.deepEqual({ ...fitted, style: original.style }, original);
  assert.equal((await call("resume.preview", { resume_id })).page_count, 1);
  await click("Download");
  await click("PDF");
  await page.getByRole("status").filter({ hasText: ".pdf" }).waitFor();
  assert.equal((await receipts()).length, 2);
  await click("Undo");
  await ready();
  assert.deepEqual(await read(resume_id), original);
  await click("Layout");
  await field("Require PDF to fit").uncheck();
  await click("Save layout");
  await ready();
  await click("Download");
  await click("PDF");
  await page.getByRole("status").filter({ hasText: ".pdf" }).waitFor();
  assert.equal((await receipts()).length, 3);
  console.log(
    "Passed style isolation, layout preview, formatting fit, Undo, protected PDF routing from both menus, Word and opt-out",
  );
}
