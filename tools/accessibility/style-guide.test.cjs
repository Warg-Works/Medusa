// Audit the approved website style board in both themes and at both layout widths.
const assert = require("node:assert/strict");
const { createRequire } = require("node:module");
const path = require("node:path");
const { test } = require("node:test");

const installed = createRequire(path.join(process.argv[2], "package.json"));
const { chromium } = installed("playwright");
const axe = installed.resolve("axe-core/axe.min.js");
const root = path.resolve(__dirname, "../..");
const origin = "https://medusa.test";
const tags = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"];
const files = new Map([
  ["/docs/style-guide.html", "text/html"],
  ["/docs/style-guide.tokens.json", "application/json"],
  ["/assets/Medusa-M.svg", "image/svg+xml"],
  ["/assets/Medusa-M-dark.svg", "image/svg+xml"],
]);

test("style guide: WCAG A/AA in light and dark, wide and narrow", async (t) => {
  const browser = await chromium.launch({ channel: "chrome", chromiumSandbox: true });
  t.after(() => browser.close());
  t.diagnostic(`Chrome ${browser.version()}`);
  for (const width of [1280, 320]) {
    const page = await browser.newPage({ viewport: { width, height: 900 } });
    try {
      await page.route("**/*", (route) => {
        const url = new URL(route.request().url());
        const type = url.origin === origin && files.get(url.pathname);
        return type
          ? route.fulfill({ path: path.join(root, url.pathname), contentType: type })
          : route.abort();
      });
      await page.goto(`${origin}/docs/style-guide.html`);
      await page.locator(".samples [data-theme=dark]").waitFor({ state: "attached" });
      await page.addScriptTag({ path: axe });
      for (const theme of ["light", "dark"]) {
        await t.test(`${width}px, ${theme}`, async () => {
          const pageTheme = page.locator(".page");
          if ((await pageTheme.getAttribute("data-theme")) !== theme) {
            await page.getByRole("button", {
              name: theme === "light" ? "Light theme" : "Dark theme",
            }).click();
          }
          assert.equal(await pageTheme.getAttribute("data-theme"), theme);
          const violations = await page.evaluate(async (values) => {
            const results = await window.axe.run({ runOnly: { type: "tag", values } });
            return results.violations.map(({ id, nodes }) => ({
              id,
              targets: nodes.map(({ target, failureSummary }) => ({ target, failureSummary })),
            }));
          }, tags);
          assert.deepEqual(violations, []);
        });
      }
    } finally {
      await page.close();
    }
  }
});
