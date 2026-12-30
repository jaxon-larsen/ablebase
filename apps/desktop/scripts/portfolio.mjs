import assert from "node:assert/strict";
import { readFileSync, existsSync } from "node:fs";
import { join } from "node:path";

import { apiCaller } from "./smoke-helpers.mjs";

export async function verifyPortfolio({
  page,
  dialogPaths: { choices, suggested, waitForCall },
  capture,
  db,
  dir,
}) {
  const call = apiCaller(page, db);
  const { entry_id } = await call("entry.create", {
    kind: "project",
    name: "Watershed atlas",
    description: "Mapping river health",
    notes: "Private survey memo",
    fields: [
      {
        id: "team",
        label: "Team size",
        kind: "text",
        content: "6",
        destination: "portfolio",
      },
    ],
  });
  await call("entry.create", {
    kind: "research",
    title: "Unpublished research",
  });
  await call("entry.create", {
    kind: "project",
    name: "Internal survey",
    exclude_from_portfolio: true,
  });
  await page.locator('nav a[href="/"]').click();
  const button = (name) => page.getByRole("button", { name, exact: true });
  const dialog = page.getByRole("dialog", { name: "Portfolio preview" });
  const open = button("Portfolio preview");
  const path = join(dir, "portfolio.json");
  choices.push(null, path, path);
  await open.click();
  await dialog.getByText("Mapping river health").waitFor({ state: "attached" });
  await capture("portfolio");
  await button("View JSON").click();
  const reviewed = JSON.parse(await dialog.locator("pre").innerText());
  assert.deepEqual(
    reviewed,
    (await call("portfolio.export", { preview: true })).portfolio,
  );
  assert.doesNotMatch(JSON.stringify(reviewed), /Private survey memo/);
  await button("Show entries").click();
  const target = dialog
    .locator("article")
    .filter({ hasText: "Watershed atlas" });
  assert.match(await target.innerText(), /Team size/);
  assert.doesNotMatch(await dialog.innerText(), /Private survey memo/);
  await dialog.getByLabel("Jump to section").selectOption("projects");
  await capture("portfolio-projects");
  const priorCalls = suggested.length;
  await button("Export JSON").click();
  await waitForCall(priorCalls + 1);
  await page.waitForFunction(() =>
    document.querySelector("dialog[open] button.primary:enabled"),
  );
  assert.equal(suggested.at(-1), "portfolio.json");
  assert.ok(!existsSync(path));
  await call("entry.update", { entry_id, description: "Updated public map" });
  await button("Export JSON").click();
  await dialog.getByRole("alert").waitFor();
  assert.ok(!existsSync(path));
  await button("Refresh preview").click();
  await dialog.getByText("Updated public map").waitFor({ state: "attached" });
  await button("Export JSON").click();
  await dialog.getByRole("status").filter({ hasText: path }).waitFor();
  const saved = JSON.parse(readFileSync(path, "utf8"));
  assert.deepEqual(
    saved,
    (await call("portfolio.export", { preview: true })).portfolio,
  );
  assert.equal(saved.entities[entry_id].notes, "Updated public map");
  await page.keyboard.press("Escape");
  assert.ok(
    await open.evaluate((element) => element === document.activeElement),
  );
  if (await button("Use dark theme").count())
    await button("Use dark theme").click();
  await page
    .locator("summary")
    .filter({ has: page.locator(".db") })
    .click();
  await page.locator('header a[href="/settings"]').click();
  await page.getByRole("heading", { name: "Settings" }).waitFor();
  await capture("settings");
  await button("Preview and export").click();
  await dialog.locator("summary").click();
  assert.match(await dialog.innerText(), /Internal survey/);
  assert.match(await dialog.innerText(), /custom types/);
  assert.doesNotMatch(
    JSON.stringify(reviewed),
    /Internal survey|Unpublished research/,
  );
  await capture("portfolio-dark");
  await page.setViewportSize({ width: 390, height: 760 });
  await capture("portfolio-narrow");
  assert.ok(
    await dialog
      .locator(".scroll")
      .evaluate((el) => el.scrollWidth <= el.clientWidth),
  );
  await button("Close").click();
  console.log(
    "Passed portfolio disclosure, cancellation, refresh, export and focus return",
  );
}
