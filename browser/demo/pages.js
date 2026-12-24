import { isWide, expect, open, test, watch } from "../test.js";

test("no page of the demo complains, nor moves sideways on a phone", async ({ page }) => {
  await open(page, "/requests");
  const links = page.getByRole("navigation", { name: "Main" }).getByRole("link");
  const urls = await links.evaluateAll((all) => all.map((a) => a.getAttribute("href")));
  expect(urls).toContain("/components");
  const problems = watch(page);
  const wide = [];
  await page.setViewportSize({ width: 390, height: 844 });
  for (const url of [...urls, "/account"]) {
    await open(page, url);
    if (await isWide(page)) wide.push(url);
  }
  // The gallery has a picture that fails on purpose.
  expect(problems.filter((problem) => !problem.includes("/components/missing.png"))).toEqual([]);
  expect(wide, "pages that move sideways").toEqual([]);
});
