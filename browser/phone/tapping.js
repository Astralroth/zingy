// Menus, windows, dates and pictures on a phone: what is pressed with a finger.
import { arrived, example, expect, isWide, middle, open, scrolled, sent, test, toast } from "../phone.js";

// As the phone does when it is turned.
const turnPhone = async (page) => {
  const { width, height } = page.viewportSize();
  await page.setViewportSize({ width: height, height: width });
};
const isInside = async (page, part) => {
  const { x, y, width, height } = await part.boundingBox();
  const { innerWidth, innerHeight } = await page.evaluate(() => ({ innerWidth, innerHeight }));
  return x >= 0 && y >= 0 && x + width <= innerWidth && y + height <= innerHeight;
};

test.describe("a menu", () => {
  test("opens inside the screen, and closes outside of it", async ({ page }) => {
    const part = await example(page, "menu");
    const [button, menu] = [part.getByRole("button", { name: "Actions" }), page.locator("#order-menu")];
    await button.tap();
    await expect(menu).toBeVisible();
    expect(await isInside(page, menu)).toBe(true);
    await page.touchscreen.tap(380, 700);
    await expect(menu).toBeHidden();
    await button.tap();
    await menu.getByRole("button", { name: "Duplicate" }).tap();
    await expect(menu).toBeHidden();
  });

  test("closes when the page is scrolled, or the phone turned", async ({ page, finger }) => {
    const part = await example(page, "menu");
    const [button, menu] = [part.getByRole("button", { name: "Actions" }), page.locator("#order-menu")];
    await button.tap();
    await expect(menu).toBeVisible();
    await finger.swipe({ x: 380, y: 700 }, { x: 380, y: 500 });
    await expect(menu).toBeHidden();
    await button.tap();
    await expect(menu).toBeVisible();
    // It would stay far from its button.
    await turnPhone(page);
    await expect(menu).toBeHidden();
  });
});

test("a help opens and closes with a finger", async ({ page }) => {
  const part = await example(page, "help");
  await part.getByRole("button", { name: "About the delivery" }).tap();
  const help = page.getByText("Working days, from the next one.", { exact: true });
  await expect(help).toBeVisible();
  await page.touchscreen.tap(380, 700);
  await expect(help).toBeHidden();
});

test.describe("a window", () => {
  for (const name of ["Open", "Open at the side"]) {
    test(`"${name}" fits, and the page behind doesn't move`, async ({ page, finger }) => {
      const part = await example(page, "modal");
      await part.getByRole("button", { name, exact: true }).tap();
      const dialog = page.getByRole("dialog");
      await expect(dialog).toBeVisible();
      expect(await isInside(page, dialog)).toBe(true);
      expect(await isWide(page)).toBe(false);
      const before = await scrolled(page);
      const { x, y } = await middle(dialog);
      await finger.swipe({ x, y }, { x, y: y - 200 });
      await finger.swipe({ x: 6, y: 700 }, { x: 6, y: 400 });
      expect(await scrolled(page)).toBe(before);
      await dialog.getByRole("button", { name: "Close" }).first().tap();
      await expect(dialog).toHaveCount(0);
    });
  }

  test("still fits after turning the phone", async ({ page }) => {
    const part = await example(page, "modal");
    await part.getByRole("button", { name: "Open at the side" }).tap();
    const dialog = page.getByRole("dialog");
    await expect(dialog).toBeVisible();
    await turnPhone(page);
    expect(await isInside(page, dialog)).toBe(true);
    await expect(dialog.getByRole("button", { name: "Close" }).first()).toBeInViewport();
  });
});

test("the fields for dates and hours fit, and are big enough for a finger", async ({ page }) => {
  for (const name of ["date-range", "time-range", "date-time-field", "duration-field"]) {
    const part = await example(page, name);
    const { x: left, width: room } = await part.boundingBox();
    for (const input of await part.locator("input:not([type=hidden])").all()) {
      const { x, width, height } = await input.boundingBox();
      expect(x + width, name).toBeLessThanOrEqual(left + room);
      expect(height, name).toBeGreaterThanOrEqual(36);
      // With smaller letters, iPhones enlarge the page when someone writes.
      expect(await input.evaluate((elt) => parseFloat(getComputedStyle(elt).fontSize)), name).toBeGreaterThanOrEqual(16);
    }
  }
});

test("another month arrives with a finger", async ({ page }) => {
  const part = await example(page, "calendar");
  await part.getByRole("link", { name: "Next" }).tap();
  await expect(part.getByRole("heading")).toHaveText(/January 2027/);
  expect(await isWide(page)).toBe(false);
});

test("the pictures of a gallery turn with a finger", async ({ page }) => {
  const part = await example(page, "gallery");
  await part.getByRole("link", { name: "A desk lamp" }).tap();
  const dialog = page.locator("dialog.picture");
  await expect(dialog).toBeVisible();
  expect(await isInside(page, dialog)).toBe(true);
  await dialog.getByRole("button", { name: "Next" }).tap();
  await expect(dialog).toHaveAccessibleName("An office chair");
  await turnPhone(page);
  expect(await isInside(page, dialog)).toBe(true);
  await expect(dialog.getByRole("button", { name: "Next" })).toBeInViewport();
  await dialog.getByRole("button", { name: "Close" }).tap();
  await expect(dialog).toHaveCount(0);
});

test("a suggestion is chosen with a finger", async ({ page }) => {
  const part = await example(page, "autocomplete");
  const input = part.getByRole("combobox").first();
  await input.tap();
  await input.pressSequentially("ana");
  const option = part.getByRole("option").first();
  await expect(option).toBeVisible();
  const text = await option.textContent();
  await option.tap();
  await expect(input).toHaveValue(text);
  await expect(option).toBeHidden();
});

test("the search of the page is opened from its menu", async ({ page }) => {
  await open(page, "/");
  await page.getByRole("banner").getByRole("button", { name: "Menu" }).tap();
  await page.getByRole("banner").getByRole("button", { name: "Go to…" }).tap();
  const dialog = page.locator("#quick-search");
  await dialog.getByRole("combobox").pressSequentially("sortable");
  await dialog.getByRole("option", { name: "SortableList", exact: true }).tap();
  await expect(page).toHaveURL("/components/sortable-list");
});

test("no field makes an iPhone enlarge the page", async ({ page }) => {
  await open(page, "/components");
  const urls = await page.locator('main a[href^="/components/"]').evaluateAll((all) => [...new Set(all.map((a) => a.pathname))]);
  const small = [];
  for (const url of urls) {
    await page.goto(url, { waitUntil: "domcontentloaded" });
    const fields = page.locator("main :is(input:not([type=hidden], [type=checkbox], [type=radio], [type=range], [type=file]), select, textarea)");
    const sizes = await fields.evaluateAll((all) => all.map((elt) => parseFloat(getComputedStyle(elt).fontSize)));
    if (sizes.some((size) => size < 16)) small.push(url);
  }
  expect(small).toEqual([]);
});
