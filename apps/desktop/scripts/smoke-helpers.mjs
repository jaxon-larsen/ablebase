import assert from "node:assert/strict";

export const apiCaller = (page, db) => (command, params = {}) =>
  page.evaluate(
    async ({ path, command, params }) => {
      const reply = await window.__TAURI_INTERNALS__.invoke("api", {
        path,
        request: { schema_version: 3, command, params },
      });
      if (!reply.ok) throw Error(reply.error.message);
      return reply.result;
    },
    { path: db, command, params },
  );

export const resumeIdFromUrl = (page) =>
  decodeURIComponent(new URL(page.url()).pathname.split("/").at(-1));

export const assertNoHorizontalOverflow = async (page) =>
  assert.ok(
    await page.evaluate(
      () => document.documentElement.scrollWidth <= innerWidth,
    ),
  );

export async function installDialogQueue(page, choices = []) {
  const suggested = [];
  const waiters = [];
  await page.exposeFunction("chooseTestPath", (options) => {
    suggested.push(options.defaultPath);
    if (!choices.length)
      throw Error("Unexpected save dialog: " + options.defaultPath);
    const next = choices.shift();
    while (waiters.length && waiters[0].count <= suggested.length) {
      waiters.shift().resolve();
    }
    return next;
  });
  const waitForCall = (count) =>
    suggested.length >= count
      ? Promise.resolve()
      : new Promise((resolve) => {
          waiters.push({ count, resolve });
          waiters.sort((a, b) => a.count - b.count);
        });
  return { choices, suggested, waitForCall };
}
