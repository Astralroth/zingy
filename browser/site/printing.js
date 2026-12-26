// What goes to paper. Chromium also makes a PDF, to count its pages.
import { example, expect, open, test } from "../test.js";

// White, whatever the theme.
const paper = "rgb(255, 255, 255)";
const color = (part, name) => part.evaluate((elt, name) => getComputedStyle(elt)[name], name);
const isDark = (rgb) => rgb.match(/\d+/g).slice(0, 3).every((part) => Number(part) < 90);

for (const [name, prepare] of Object.entries({
  "the system is dark": (page) => page.emulateMedia({ colorScheme: "dark" }),
  "someone chose dark": (page) => page.addInitScript(() => localStorage.setItem("zingy-theme", "dark")),
})) {
  test(`when ${name}, paper is still white`, async ({ page }) => {
    await prepare(page);
    await open(page, "/components/table");
    const body = page.locator("body");
    expect(await color(body, "backgroundColor")).not.toBe(paper);
    expect(isDark(await color(body, "color"))).toBe(false);
    await page.emulateMedia({ media: "print" });
    expect(await color(body, "backgroundColor")).toBe(paper);
    expect(isDark(await color(body, "color"))).toBe(true);
    expect(isDark(await color(page.locator("td").first(), "color"))).toBe(true);
  });
}

test("what can only be pressed stays out, and the rest doesn't", async ({ page }) => {
  await example(page, "menu");
  await page.emulateMedia({ media: "print" });
  await expect(page.getByRole("banner")).toBeHidden();
  await expect(page.getByRole("main").getByRole("button")).toHaveCount(0);
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
  await page.emulateMedia({ media: "screen" });
  let part = await example(page, "tags-field");
  await page.emulateMedia({ media: "print" });
  await expect(part.locator(".chosen button").first()).toBeHidden();
  await expect(part.getByText("Fragile")).toBeVisible();
  part = await example(page, "carousel");
  // One slide under the other.
  await expect(part.getByText("Orders by phone")).toBeInViewport();
  await expect(part.getByText("Longer hours")).toBeInViewport();
});

test("the menu at the side leaves no gap", async ({ page }) => {
  await example(page, "table");
  await page.emulateMedia({ media: "print" });
  await expect(page.locator(".side-nav")).toBeHidden();
  const left = (part) => part.evaluate((elt) => elt.getBoundingClientRect().left);
  expect(await left(page.locator("h1"))).toBeLessThan((await left(page.locator("main"))) + 20);
});

test("colors that say something are printed", async ({ page }) => {
  await page.emulateMedia({ media: "print" });
  for (const [name, selector] of [["heatmap", ".heatmap td"], ["radio-group", ".joined label:has(:checked)"], ["steps", ".steps [aria-current]"]]) {
    const part = await example(page, name);
    expect(await color(part.locator(selector).first(), "printColorAdjust"), name).toBe("exact");
  }
});

test("dates are printed whole, and not how long ago they were", async ({ page }) => {
  const part = await example(page, "countdown");
  const time = part.locator("time");
  const before = await time.textContent();
  await page.evaluate(() => dispatchEvent(new Event("beforeprint")));
  await expect(time).toHaveText(/2029|2030/);
  await expect(time).not.toHaveText(before);
});

test.describe("a sheet to print", () => {
  test("from its button goes alone, and the page comes back", async ({ page }) => {
    // The window of the browser would wait for someone.
    await page.addInitScript(() => (window.print = () => (window.printed = document.querySelectorAll(".only-printed").length)));
    const part = await example(page, "print-sheet");
    const sheet = part.locator(".print-sheet");
    await part.getByRole("button", { name: "Print" }).click();
    expect(await page.evaluate(() => window.printed)).toBe(1);
    await page.emulateMedia({ media: "print" });
    await expect(sheet).toBeVisible();
    await expect(page.getByRole("heading", { level: 1 })).toBeHidden();
    await expect(page.locator(".source").first()).toBeHidden();
    await page.evaluate(() => dispatchEvent(new Event("afterprint")));
    await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
  });

  test("a long one takes several pages, without cutting a row", async ({ page, browserName }) => {
    test.skip(browserName !== "chromium", "only Chromium makes PDFs");
    const part = await example(page, "print-sheet");
    const sheet = part.locator(".print-sheet");
    const pages = async () => {
      const pdf = await page.pdf({ format: "A4" });
      return pdf.toString("latin1").match(/\/Type\s*\/Page\b/g).length;
    };
    await sheet.evaluate((elt) => elt.classList.add("only-printed"));
    expect(await pages()).toBe(1);
    await sheet.locator("tbody").evaluate((body) => {
      for (let i = 0; i < 60; i++) body.append(body.rows[0].cloneNode(true));
    });
    expect(await pages()).toBeGreaterThan(1);
    expect(await pages()).toBeLessThan(5);
    await page.emulateMedia({ media: "print" });
    for (const [selector, name, value] of [["tbody tr", "breakInside", "avoid"], ["thead", "display", "table-header-group"], ["tfoot", "display", "table-row-group"]]) {
      expect(await color(sheet.locator(selector).first(), name), selector).toBe(value);
    }
  });
});

test("nothing of a chart is printed over another page", async ({ page }) => {
  await page.emulateMedia({ media: "print" });
  let part = await example(page, "schedule");
  await expect(part.locator(".schedule .lines")).toBeHidden();
  await expect(part.locator(".schedule .hours")).toBeVisible();
  for (const name of ["schedule", "line-chart", "donut"]) {
    part = await example(page, name);
    expect(await color(part.locator(`.${name}`), "breakInside"), name).toBe("avoid");
  }
});
