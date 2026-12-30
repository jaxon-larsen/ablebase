import assert from "node:assert/strict";

import { apiCaller, resumeIdFromUrl } from "./smoke-helpers.mjs";

export async function verifySelection({
  page,
  db,
  ready,
  button,
  click,
  checkbox,
  drafts,
  experience,
  field,
}) {
  const resume_id = resumeIdFromUrl(page);
  const command = apiCaller(page, db);
  const readDraft = () => command("resume.get", { resume_id });
  const original = await readDraft();
  const work = original.document.sections.find((s) => s.title === "Experience");
  const picked = work.placements.find((p) => p.children.length);
  await command("resume.edit", {
    resume_id,
    expected_revision: original.revision,
    edits: [
      { op: "rename", label: "Selection check" },
      {
        op: "update_placement",
        placement_id: picked.children[0].id,
        hidden: true,
      },
      {
        op: "update_placement",
        placement_id: picked.id,
        fields: { title: "Local job title" },
      },
      { op: "duplicate_placement", placement_id: picked.id },
      {
        op: "add_placement",
        section_id: work.id,
        placement: { kind: "paragraph", fields: { text: "Local paragraph" } },
      },
    ],
  });
  const beforeSelection = await readDraft();
  const openCheck = async () => {
    await drafts();
    await page.getByRole("link", { name: /Selection check/ }).click();
    await ready();
    await experience();
    await click("Choose from Library");
    await button("Done").waitFor();
  };
  await openCheck();
  await click("Done");
  assert.deepEqual(await readDraft(), beforeSelection);
  await experience();
  await click("Choose from Library");
  await field("Search evidence").fill("Local job title");
  await checkbox(/Local job title.*Copy 2/).uncheck();
  await field("Search evidence").fill("unrelated search");
  await click("Preview changes");
  await button("Apply selection").waitFor();
  assert.deepEqual(await readDraft(), beforeSelection);
  await click("Apply selection");
  await ready();
  const afterSelection = await readDraft();
  const expected = structuredClone(beforeSelection.document);
  const prior = expected.sections.find((s) => s.id === work.id);
  prior.placements.splice(
    prior.placements.findIndex((p) => p.id === picked.id) + 1,
    1,
  );
  assert.deepEqual(afterSelection.document, expected);
  assert.equal(afterSelection.revision, beforeSelection.revision + 1);
  await openCheck();
  assert.equal(await checkbox(/Local job title/).count(), 1);
  await click("Done");
  await click("Undo");
  await page
    .getByText("Revision " + (afterSelection.revision + 1), { exact: true })
    .waitFor();
  assert.deepEqual((await readDraft()).document, beforeSelection.document);
  console.log(
    "Passed occurrence removal, no-op selection, hidden content, local wording, reopen and undo",
  );
}
