import { example, expect, isWide, open, test } from "../test.js";

const look = (page) =>
  page.evaluate(() => {
    const style = (selector) => getComputedStyle(document.querySelector(selector));
    return {
      page: style("body").backgroundColor,
      letters: style("body").fontSize,
      headings: style("h1").fontFamily,
      corners: style(".example .button").borderTopLeftRadius,
    };
  });

test("a theme changes the whole page, in light and in dark", async ({ page }) => {
  await open(page, "/docs/theme");
  const part = page.locator(".example").first();
  const before = await look(page);
  expect(before).toEqual({ page: "rgb(246, 247, 249)", letters: "16px", headings: "system-ui, sans-serif", corners: "8px" });

  await part.getByText("Warm", { exact: true }).click();
  await expect(page.getByRole("radio", { name: "Warm" })).toBeChecked();
  const warm = await look(page);
  expect(warm).toMatchObject({ page: "rgb(249, 244, 234)", corners: "12px" });
  expect(warm.headings).toContain("Georgia");
  // What each person chooses, and not only what the system says.
  await page.getByRole("button", { name: "Change between light and dark" }).click();
  expect((await look(page)).page).toBe("rgb(28, 23, 18)");
  await page.getByRole("button", { name: "Change between light and dark" }).click();

  await part.getByText("Compact", { exact: true }).click();
  expect(await look(page)).toMatchObject({ page: "rgb(238, 241, 242)", letters: "15px", corners: "0px" });
  await part.getByText("Zingy", { exact: true }).click();
  expect(await look(page)).toEqual(before);
});

// Each theme as an application would have it: in its style sheet, after the one of Zingy.
for (const theme of ["warm", "compact"]) {
  test(`with the theme ${theme}, no page moves sideways on a phone`, async ({ page, request }) => {
    const all = await (await request.get("/site.css")).text();
    const body = all.replace(`:root:has([name=look][value=${theme}]:checked)`, ":root");
    await page.route("**/site.css", (route) => route.fulfill({ contentType: "text/css", body }));
    await page.setViewportSize({ width: 390, height: 844 });
    const wide = [];
    for (const name of ["hx-form", "table", "editable-table", "calendar", "donut", "org-chart", "flow", "print-sheet"]) {
      await example(page, name);
      if (await isWide(page)) wide.push(name);
    }
    expect(wide).toEqual([]);
  });
}

test("the colors of an application give way to the ones of high contrast", async ({ page }) => {
  const own = ":root { --series-1: rgb(255, 0, 0); }";
  await page.route("**/site.css", (route) => route.fulfill({ contentType: "text/css", body: own }));
  const part = await example(page, "donut");
  const color = () => part.locator("path, circle").first().evaluate((shape) => getComputedStyle(shape).stroke);
  expect(await color()).toBe("rgb(255, 0, 0)");
  await page.emulateMedia({ forcedColors: "active" });
  expect(await color()).not.toBe("rgb(255, 0, 0)");
});
