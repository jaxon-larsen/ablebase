import assert from "node:assert/strict";
import { apiCaller } from "./smoke-helpers.mjs";

// Opt-in because populating a thousand entries is slow on debug builds.
export async function measureLibrary({ page, db, field, click, drafts }) {
  const api = apiCaller(page, db);
  await page.addInitScript(() => {
    // Exclude Vite startup. Measure from the shell's first connecting state.
    const observer = new MutationObserver(() => {
      if (document.querySelector(".banner-info")) {
        performance.mark("connecting");
        observer.disconnect();
      }
    });
    observer.observe(document, { subtree: true, childList: true });
  });
  const measure = (action, expected) =>
    page.evaluate(async ({ action, expected }) => {
      const start = action === "open"
        ? performance.getEntriesByName("connecting")[0].startTime
        : performance.now();
      if (action === "return") document.querySelector('nav a[href="/"]').click();
      if (action === "save") document.querySelector("dialog[open] .primary").click();
      await new Promise((resolve, reject) => {
        const deadline = performance.now() + 10000;
        function check() {
          const ready = document.querySelector("article .title") &&
            !document.querySelector('main [aria-busy="true"], dialog[open]') &&
            (!expected || document.querySelector("article .title").innerText.includes(expected));
          if (ready) requestAnimationFrame(resolve);
          else if (performance.now() > deadline) reject(Error("Library did not become ready"));
          else requestAnimationFrame(check);
        }
        requestAnimationFrame(check);
      });
      return Math.round(performance.now() - start);
    }, { action, expected });

  for (const extra of [0, 1000]) {
    for (let i = 0; i < extra; i++) {
      await api("entry.create", {
        kind: "project",
        name: "Data visualisation " + i,
        date: "2025",
        skills: [{ name: "Python" }],
        changes: { bullets: [
          { text: "Created a dashboard for regional transit ridership." },
          { text: "Added support for comparing weekly and monthly trends." },
        ] },
      });
    }
    const samples = { open: [], return: [], save: [] };
    for (let i = 0; i <= 20; i++) {
      await page.reload({ waitUntil: "domcontentloaded" });
      await page.waitForFunction(() => performance.getEntriesByName("connecting").length);
      const open = await measure("open");
      await drafts();
      await page.locator("#new-resume").waitFor();
      const back = await measure("return");
      await page.locator("article .title").first().click();
      const name = "Demo profile " + extra + "-" + i;
      await field("Full name").fill(name);
      const save = await measure("save", name);
      if (i) {
        samples.open.push(open);
        samples.return.push(back);
        samples.save.push(save);
      }
    }
    for (const [key, times] of Object.entries(samples)) {
      times.sort((a, b) => a - b);
      console.log(extra + " extra projects", key, "median", (times[9] + times[10]) / 2, "ms, p95", times[18], "ms");
    }
  }
  const articles = page.locator("article");
  const initialCount = await articles.count();
  assert.ok(initialCount > 0 && initialCount < 1014);
  await page.getByRole("button", { name: "Show more entries" }).scrollIntoViewIfNeeded();
  await articles.nth(initialCount).waitFor();
  await field("Search library").fill("visualisation 999");
  const last = articles.filter({ hasText: "Data visualisation 999" }).filter({ has: page.locator(".skills") });
  await last.getByRole("button", { name: "Python", exact: true }).click();
  await click("Back to Data visualisation 999");
  assert.equal(await field("Search library").inputValue(), "visualisation 999");
  await drafts();
  const { entry_id } = await api("entry.create", { kind: "project", name: "External change" });
  await page.locator('nav a[href="/"]').click();
  await field("Search library").fill("External change");
  await page.locator('[id="record-' + entry_id + '"]').waitFor();
}
