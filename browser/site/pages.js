// Every page of the site, on a wide screen and on a phone.
import { isWide, expect, open, test, watch } from "../test.js";

const check = async (page, urls) => {
  expect(urls.length).toBeGreaterThan(0);
  const problems = watch(page);
  const wide = [];
  for (const url of urls) {
    await page.setViewportSize({ width: 1280, height: 800 });
    await open(page, url);
    if (await isWide(page)) wide.push(`${url} at 1280`);
    await page.setViewportSize({ width: 390, height: 844 });
    if (await isWide(page)) wide.push(`${url} at 390`);
  }
  expect(problems).toEqual([]);
  expect(wide, "pages that move sideways").toEqual([]);
};

const linksIn = async (page, url, start) => {
  await open(page, url);
  const links = await page.locator(`main a[href^="${start}"]`).evaluateAll((all) => all.map((a) => a.getAttribute("href")));
  return [...new Set(links.map((link) => link.split("#")[0]))];
};

test("the start and the guide", async ({ page }) => {
  const guide = await linksIn(page, "/docs", "/docs");
  expect(guide).toContain("/docs/security");
  await check(page, ["/", ...guide]);
});

// By halves, to do them at the same time.
for (const half of [0, 1]) {
  test(`the components, part ${half + 1}`, async ({ page }) => {
    const all = await linksIn(page, "/components", "/components");
    expect(all).toContain("/components/menu");
    await check(page, all.filter((_, i) => i % 2 === half));
  });
}

for (const part of [0, 1, 2]) {
  test(`the API, part ${part + 1}`, async ({ page }) => {
    const all = await linksIn(page, "/api", "/api");
    expect(all).toContain("/api/hx");
    await check(page, all.filter((_, i) => i % 3 === part));
  });
}
