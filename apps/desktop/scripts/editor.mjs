import assert from "node:assert/strict";

import { apiCaller } from "./smoke-helpers.mjs";

// At 390px the saved preview may wrap Download and its menu as a pair.
export async function checkNarrowToolbar(page, button, { saved, preview }) {
  const zoom = ["Fit page", "Fit width"];
  const actions = saved ? ["Download", "Résumé actions"] : ["Save draft"];
  const editing = [...(preview ? zoom : []), "Undo", "Redo"];
  const { width, height } = page.viewportSize();
  const context = [width, saved ? "saved" : "draft", preview ? "preview" : "outline"].join(" ");
  if (!preview) {
    for (const name of zoom)
      assert.ok(await button(name).isHidden(), context + " shows " + name);
  }
  const rows = saved && preview ? [editing, actions] : [[...editing, ...actions]];
  for (const row of rows) {
    let center;
    for (const name of row) {
      const control = button(name);
      const box = await control.boundingBox();
      assert.ok(await control.isVisible() && box && box.x >= 0 && box.y >= 0 &&
        box.x + box.width <= width && box.y + box.height <= height,
        context + " clips " + name);
      const y = box.y + box.height / 2;
      center ??= y;
      assert.ok(Math.abs(y - center) < 2, context + " wraps " + name + " away from " + row[0]);
    }
  }
}

export async function verifyEditor({
  page,
  db,
  ready,
  button,
  click,
  drafts,
  experience,
  field,
  capture,
}) {
  const call = apiCaller(page, db);
  const label = "Transit engineering";
  const { resume_id } = await call("resume.create", {
    label,
    sections: [
      { id: "work", title: "Experience", sources: ["experience"] },
      { id: "projects", title: "Projects", sources: ["project"] },
    ],
  });
  const text =
    "Built a service reliability dashboard that combined passenger counts, route changes and bus locations to highlight repeated delays across three counties and guide the next round of timetable adjustments.";
  const role = (id, title, organization, children = []) => ({
    op: "add_placement",
    section_id: "work",
    placement: { kind: "role", id, fields: { title, organization }, children },
  });
  const bullet = (id, text) => ({ id, kind: "bullet", fields: { text } });
  await call("resume.edit", {
    resume_id,
    expected_revision: 1,
    edits: [
      role("analyst", "Data analyst", "Metro Transit", [
        bullet("first", text),
        bullet("second", text),
      ]),
      role("engineer", "Systems engineer", "Rain City", [
        bullet("third", "Maintained the rider alerts service."),
      ]),
      { op: "update_placement", placement_id: "third", hidden: true },
    ],
  });
  const read = () => call("resume.get", { resume_id });
  const rows = async () => (await read()).document.sections[0].placements;
  const open = async () => {
    await drafts();
    await field("Search résumés").fill(label);
    await page.getByRole("link", { name: new RegExp(label) }).click();
    await ready();
  };
  const revision = async (n) => {
    await page.getByText("Revision " + n, { exact: true }).waitFor();
    await ready();
  };
  const hit = (id) => page.locator('[data-placement="' + id + '"]');
  const share = async () => {
    await click("Preview library change");
    await button("Confirm library change").waitFor();
  };
  const confirm = async () => {
    await click("Confirm library change");
    await ready();
  };
  await page.setViewportSize({ width: 1280, height: 840 });
  await open();
  assert.ok((await hit("second").count()) > 1);
  await hit("second").last().click();
  const inline = page.locator(".proof textarea");
  assert.equal(await inline.count(), 1);
  await inline.evaluate((el) => el.setSelectionRange(3, 3));
  await page.keyboard.type("A");
  assert.equal(await inline.evaluate((el) => el.selectionStart), 4);
  await inline.fill(text);
  assert.equal(await inline.inputValue(), text);
  const replacement =
    "Cut peak service delays by 12% after revising three schedules.";
  await inline.fill(replacement);
  await click("Preview changes");
  const preview = page.getByText("Unsaved preview", { exact: true });
  await preview.waitFor();
  assert.equal((await rows())[0].children[1].fields.text, text);
  await field("Text").fill(replacement + "x");
  await preview.waitFor({ state: "hidden" });
  await field("Text").fill(replacement);
  await click("Just this résumé");
  await revision(3);
  assert.deepEqual(
    (await rows())[0].children.map((c) => c.fields.text),
    [text, replacement],
  );
  const work = await experience();
  await work.locator(".child .wording").filter({ hasText: replacement }).click();
  assert.equal(await inline.inputValue(), replacement);
  assert.equal(await field("Text").count(), 0);
  await click("Discard");
  await experience();
  await button("Reorder Data analyst").press("ArrowDown");
  await revision(4);
  assert.equal((await rows())[1].id, "analyst");
  const drag = button("Reorder Data analyst"),
    drop = button("Reorder Systems engineer");
  await drag.scrollIntoViewIfNeeded();
  await drag.dragTo(drop);
  await revision(5);
  assert.equal((await rows())[0].id, "analyst");
  await page.getByText("Hidden items (1)").click();
  await click("Restore");
  await revision(6);
  assert.equal((await rows())[1].children[0].hidden, false);
  await click("Undo");
  await revision(7);
  await click("Redo");
  await revision(8);
  await open();
  assert.equal((await rows())[1].children[0].hidden, false);
  await (await experience()).locator(".create-here > summary").click();
  await click("Add role");
  await field("Title").fill("Mobility planner");
  await field("Organization").fill("Cascadia");
  await page.getByText("Fields and links", { exact: true }).click();
  await click("Add link");
  await field("Link label").fill("GitHub");
  await click("Add link");
  await field("Link label").last().fill("github");
  await page.getByText("Give each link a different label.").waitFor();
  assert.ok(await button("Add to Library").isDisabled());
  await button("Remove link").last().click();
  await button("Remove link").click();
  await field("Bullets (one per line)").fill(
    "Coordinated 18 freight studies.\nDrafted an internal budget.",
  );
  await click("Add to Library");
  await page.getByRole("checkbox", { name: /Drafted an internal/ }).uncheck();
  await share();
  assert.equal(
    await page
      .locator(".review")
      .getByText(/Drafted an internal/)
      .count(),
    0,
  );
  assert.equal((await rows()).length, 2);
  await confirm();
  await revision(9);
  const added = (await rows()).find(
    (p) => p.fields.title === "Mobility planner",
  );
  assert.ok(
    added.source_id &&
      added.children[0].source_id &&
      !added.children[1].source_id,
  );
  const entry = async (id) =>
    (await call("entry.list")).entries.find((e) => e.id === id);
  const saved = await entry(added.source_id);
  assert.equal(saved.bullets.length, 1);
  assert.equal(saved.data.exclude_from_portfolio, false);
  assert.equal(saved.bullets[0].exclude_from_portfolio, false);
  await click("Undo");
  await revision(10);
  assert.equal((await rows()).length, 2);
  assert.deepEqual(await entry(added.source_id), saved);
  await click("Redo");
  await revision(11);
  const child = added.children[0],
    alt = "Led 18 freight studies across the region.";
  await hit(child.id).first().click();
  await inline.fill(alt);
  await click("Apply to Library");
  await page
    .getByRole("combobox", { name: "Wording" })
    .selectOption({ label: "Save as alternative" });
  await share();
  await capture("editor-sharing");
  await confirm();
  await revision(12);
  assert.equal(
    (await entry(added.source_id)).bullets[0].text,
    child.fields.text,
  );
  await hit(child.id).first().click();
  await button("Current alternative").waitFor();
  await click("Use primary wording");
  await revision(13);
  await hit(child.id).first().click();
  await page.getByText("Library wording").click();
  await click("Use alternative");
  await revision(14);
  assert.equal(
    (await rows()).find((p) => p.id === added.id).children[0].fields.text,
    alt,
  );
  const original = await entry("profile");
  await click("Contact details");
  await field("Email").fill("applicant@example.org");
  await field("Full name").fill("Private name");
  await click("Hide Phone");
  await click("Update profile");
  const email = page.getByRole("checkbox", { name: /Email/ });
  assert.equal(await email.isChecked(), false);
  await email.check();
  await share();
  await call("entry.update", {
    entry_id: "profile",
    email: "another@example.org",
  });
  await click("Confirm library change");
  await page.locator(".editor [role=alert]").waitFor();
  assert.equal((await read()).revision, 14);
  assert.equal((await entry("profile")).data.email, "another@example.org");
  await click("Back to edit");
  assert.equal(await field("Email").inputValue(), "applicant@example.org");
  await click("Update profile");
  await email.check();
  await share();
  await page
    .locator(".review")
    .getByText(/another@example.org/)
    .waitFor();
  await confirm();
  await revision(15);
  const profile = await entry("profile");
  assert.equal(profile.data.full_name, original.data.full_name);
  assert.equal(profile.data.email, "applicant@example.org");
  assert.deepEqual((await read()).document.hidden_contact, ["phone"]);
  await open();
  await capture("editor");
  await page.setViewportSize({ width: 390, height: 760 });
  await checkNarrowToolbar(page, button, { saved: true, preview: false });
  await click("Page preview");
  await checkNarrowToolbar(page, button, { saved: true, preview: true });
  await click("Outline");
  await experience();
  assert.ok(
    await page.evaluate(
      () => document.documentElement.scrollWidth <= innerWidth,
    ),
  );
  await capture("editor-narrow");
  await page.setViewportSize({ width: 1280, height: 840 });
  await click("Use dark theme");
  await hit("second").last().click();
  await capture("editor-wording");
  await click("Discard");
  await click("Use light theme");
  await click("Add from Library");
  await field("Search evidence").fill("Mobility planner");
  await click("Done");
  await ready();
  await page.getByRole("button", { name: /^Compare with Library/ }).click();
  await button("Check links").waitFor();
  await click("Done");
  await ready();
  // A local role can later be shared with one edited child. Neither the other bullet nor its text leaves the draft.
  await hit("second").last().click();
  await inline.fill("Reduced peak service delays by 12%.");
  await click("Add to Library");
  await page
    .getByRole("checkbox", { name: /Save Data analyst with this bullet/ })
    .check();
  await share();
  await confirm();
  await revision(16);
  const analyst = (await rows())[0];
  assert.ok(
    analyst.source_id &&
      analyst.children[1].source_id &&
      !analyst.children[0].source_id,
  );
  assert.equal((await entry(analyst.source_id)).bullets.length, 1);
  await hit("second").first().click();
  const latest = "Reduced peak service delays by 14%.";
  await inline.fill(latest);
  await click("Apply to Library");
  await share();
  await confirm();
  await revision(17);
  assert.equal((await entry(analyst.source_id)).bullets[0].text, latest);
  const section = await experience();
  await section
    .locator(".item:not(.child)")
    .first()
    .locator(".add > summary")
    .click();
  await section
    .locator(".item:not(.child)")
    .first()
    .getByRole("button", { name: "Choose from Library" })
    .click();
  const selected = page.getByRole("checkbox", { name: /Reduced peak/ });
  assert.equal(await selected.isChecked(), true);
  await selected.uncheck();
  await click("Preview changes");
  await click("Apply selection");
  await revision(18);
  assert.deepEqual(
    (await rows())[0].children.map((p) => p.id),
    ["first"],
  );
  await open();
  assert.equal((await rows())[0].children.length, 1);
  await click("Undo");
  await revision(19);
  assert.deepEqual(
    (await rows())[0].children.map((p) => p.id),
    ["first", "second"],
  );
  await click("Add from Library");
  await field("Search evidence").fill("Python");
  await page
    .getByRole("checkbox", { name: /^Python/ })
    .first()
    .check();
  await click("Preview changes");
  await click("Apply selection");
  await revision(20);
  assert.ok(
    (await read()).document.sections.some(
      (s) => s.title === "Skills" && s.placements.length,
    ),
  );
  console.log(
    "Passed wrapped occurrences, drag and keyboard order, hidden recovery, history, selective sharing, alternatives and contact conflicts",
  );
}

export async function verifyRecovery({
  page,
  db,
  drafts,
  ready,
  click,
  button,
  field,
}) {
  const call = apiCaller(page, db);
  const { entry_id } = await call("entry.create", {
    kind: "project",
    name: "Field guide",
  });
  const update = (name) => call("entry.update", { entry_id, name });
  await update("Field guide v2");
  await page
    .locator("summary")
    .filter({ has: page.locator(".db") })
    .click();
  await page.locator('header a[href="/history"]').click();
  const row = page
    .locator("#history .row")
    .filter({ hasText: entry_id })
    .first();
  await row.getByRole("button", { name: "Review revert" }).click();
  const dialog = page.getByRole("dialog");
  await dialog
    .getByText("After revert · Field guide", { exact: true })
    .waitFor();
  await update("Field guide v3");
  // Dispatch cancellation in the same task, before the native response.
  assert.ok(
    await button("Apply revert").evaluate(async (el) => {
      const dialog = el.closest("dialog");
      el.click();
      await Promise.resolve();
      dialog.dispatchEvent(new Event("cancel", { cancelable: true }));
      await Promise.resolve();
      return dialog.open && dialog.querySelector("fieldset").disabled;
    }),
  );
  await button("Refresh preview").waitFor();
  assert.equal(await button("Apply revert").count(), 0);
  await click("Refresh preview");
  await dialog.getByText("Current · Field guide v3").waitFor();
  const override = field("Overwrite newer changes");
  assert.ok(await button("Apply revert").isDisabled());
  await override.check();
  await update("Field guide v4");
  await click("Apply revert");
  await click("Refresh preview");
  await dialog.getByText("Current · Field guide v4").waitFor();
  assert.ok(!(await override.isChecked()));
  await override.check();
  await click("Apply revert");
  await dialog.waitFor({ state: "hidden" });
  assert.equal(
    (await call("entry.get", { entry_id })).data.name,
    "Field guide",
  );
  assert.equal(await page.getByRole("alert").count(), 0);

  const label = "Recovery check";
  const { resume_id } = await call("resume.create", {
    label,
    sections: [{ id: "work", title: "Experience", sources: ["experience"] }],
  });
  await drafts();
  await field("Search résumés").fill(label);
  await page.getByRole("link", { name: new RegExp(label) }).click();
  await ready();
  await page.getByText("Content suggestions", { exact: true }).click();
  await click("Suggest additions");
  await button("Apply proposed changes").waitFor();
  await call("resume.edit", {
    resume_id,
    expected_revision: 1,
    edits: [{ op: "rename", label: "Renamed by CLI" }],
  });
  await click("Apply proposed changes");
  await button("Refresh suggestions").waitFor();
  assert.doesNotMatch(
    await page.locator(".editor fieldset").innerText(),
    /After ·|No changes suggested/,
  );
  await click("Refresh suggestions");
  await page.getByRole("heading", { name: "Renamed by CLI" }).waitFor();
  await click("Apply proposed changes");
  await ready();
  assert.equal((await call("resume.get", { resume_id })).revision, 3);
  await call("entry.update", {
    entry_id: "profile",
    links: { Handbook: "https://example.org/old" },
  });
  await click("Contact details");
  await field("Full name").fill("Morgan Lee");
  await page.getByText("Fields and links", { exact: true }).click();
  await click("Add link");
  await field("Link label").last().fill("handbook");
  await field("Link address").last().fill("https://example.org/new");
  await click("Update profile");
  await page.getByRole("checkbox", { name: /handbook/i }).check();
  await click("Preview library change");
  const review = page.locator(".review");
  await review
    .getByText("Current · https://example.org/old", { exact: true })
    .waitFor();
  assert.equal(
    await review.getByText("https://example.org/new", { exact: true }).count(),
    1,
  );
  await click("Confirm library change");
  await ready();
  assert.equal(
    (await call("entry.get", { entry_id: "profile" })).data.links.Handbook,
    "https://example.org/new",
  );
  await call("entry.update", {
    entry_id: "profile",
    email: "concurrent@example.org",
  });
  await page.locator("#compare-library").click();
  await button("Keep résumé").first().click();
  await page.getByText("Revision 5", { exact: true }).waitFor();
  await click("Done");
  assert.ok(
    await page
      .locator("#compare-library")
      .evaluate((el) => el === document.activeElement),
  );
  console.log(
    "Passed stale revert, explicit override, suggestion refresh, shared link review and focus return",
  );
}
