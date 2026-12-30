import assert from "node:assert/strict";

export const apiCaller =
  (page, db) =>
  (command, params = {}) =>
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

// Read rendered sRGB colors, including transparent backgrounds up to the page.
async function checkContrast(locator, label, kind) {
  const checks = await locator.evaluate((el, kind) => {
    const rgb = (value) => {
      if (!/^rgba?\(/.test(value)) throw Error("Unexpected color " + value);
      return value.match(/[\d.]+/g).map(Number);
    };
    const over = ([r, g, b, alpha = 1], bg) =>
      [r, g, b].map((v, i) => v * alpha + bg[i] * (1 - alpha));
    const background = (node) =>
      node
        ? over(
            rgb(getComputedStyle(node).backgroundColor),
            background(node.parentElement),
          )
        : [255, 255, 255];
    const light = (pixels) => {
      const [r, g, b] = pixels.map((value) => {
        const v = value / 255;
        return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
      });
      return 0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05;
    };
    const ratio = (value, bg) => {
      const contrast = light(over(rgb(value), bg)) / light(bg);
      return Math.max(contrast, 1 / contrast);
    };
    const css = getComputedStyle(el);
    const outside = background(el.parentElement);
    const inside = background(el);
    const results = [["text", ratio(css.color, inside), 4.5]];
    if (kind === "search") {
      const placeholder = getComputedStyle(el, "::placeholder");
      results.push(["placeholder", ratio(placeholder.color, inside), 4.5]);
    }
    if (kind === "search" || kind === "sort") {
      results.push([
        "border",
        parseFloat(css.borderTopWidth) && ratio(css.borderTopColor, outside),
        3,
      ]);
    }
    if (kind !== "muted") {
      if (!el.matches(":focus-visible")) throw Error("Missing keyboard focus");
      const { x, y, width, height } = el.getBoundingClientRect();
      for (const dy of [2, height / 2, height - 2]) {
        if (!el.contains(document.elementFromPoint(x + width / 2, y + dy)))
          throw Error(
            "Focused control is clipped or covered: " +
              el.outerHTML.slice(0, 140),
          );
      }
      results.push([
        "focus ring",
        parseFloat(css.outlineWidth) && ratio(css.outlineColor, outside),
        3,
      ]);
    }
    return results;
  }, kind);
  for (const [part, ratio, minimum] of checks) {
    assert.ok(
      ratio >= minimum,
      `${label} ${part} contrast ${ratio.toFixed(2)} < ${minimum}`,
    );
  }
}

export async function verifyBrowserAccess(page, library) {
  const search = library ? "Search library" : "Search résumés";
  const controls = [
    ["search", "searchbox", search],
    ["sort", "combobox", library ? "Sort entries" : "Sort résumés"],
    [
      "primary",
      library ? "button" : "link",
      library ? "New entry" : "New résumé",
    ],
  ];
  const muted = page.locator(library ? "article p.muted" : "li time").first();
  for (const theme of ["dark", "light"]) {
    const toggle = page.getByRole("button", {
      name: "Use " + theme + " theme",
    });
    if (await toggle.count()) await toggle.click();
    assert.equal(await page.locator("html").getAttribute("data-theme"), theme);
    for (const [width, height] of [
      [390, 760],
      [900, 600],
      [1280, 840],
    ]) {
      const context = search + " " + theme + " " + width;
      await page.setViewportSize({ width, height });
      await assertNoHorizontalOverflow(page);
      await page.getByRole("heading", { level: 1 }).click();
      // Exercise the shortcut from below the sticky masthead.
      await page.evaluate(() => window.scrollTo(0, document.body.scrollHeight));
      await page.keyboard.press("/");
      for (const [kind, role, name] of controls) {
        if (kind !== "search") await page.keyboard.press("Tab");
        const control = page.getByRole(role, { name, exact: true });
        await checkContrast(control, context + " " + name, kind);
      }
      await checkContrast(muted, context + " muted", "muted");
    }
  }
  await page.evaluate(() => window.scrollTo(0, 0));
  await page.getByRole("heading", { level: 1 }).click();
  console.log(
    "Passed contrast, focus, accessible names and browser widths for " + search,
  );
}

export async function installDialogQueue(page, choices = []) {
  const suggested = [];

  await page.exposeFunction("chooseTestPath", (options) => {
    suggested.push(options.defaultPath);
    if (!choices.length)
      throw Error("Unexpected save dialog: " + options.defaultPath);
    return choices.shift();
  });
  // Use Playwright's timeout so a missing dialog fails instead of hanging CI.
  await page.exposeFunction("saveDialogCount", () => suggested.length);
  const waitForCall = (count) =>
    page.waitForFunction(
      async (n) => (await window.saveDialogCount()) >= n,
      count,
    );
  return { choices, suggested, waitForCall };
}
