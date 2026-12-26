import { arrived, example, expect, open, test, toast } from "../test.js";

test.describe("a menu", () => {
  test("opens with the keyboard, and Escape gives the focus back", async ({ page }) => {
    const part = await example(page, "menu");
    const button = part.getByRole("button", { name: "Actions" });
    const print = part.getByRole("link", { name: "Print" });
    await button.focus();
    await page.keyboard.press("Enter");
    await expect(print).toBeVisible();
    // Next to its button.
    const [above, below] = [await button.boundingBox(), await part.getByRole("list").boundingBox()];
    expect(Math.abs(below.x - above.x)).toBeLessThan(2);
    expect(below.y).toBeGreaterThanOrEqual(above.y + above.height);
    await page.keyboard.press("Tab");
    await expect(print).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(part.getByRole("button", { name: "Duplicate" })).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(print).toBeHidden();
    await expect(button).toBeFocused();
  });

  test("closes after choosing, by pressing outside and when the page moves", async ({ page }) => {
    const part = await example(page, "menu");
    const button = part.getByRole("button", { name: "Actions" });
    const duplicate = part.getByRole("button", { name: "Duplicate" });
    await button.click();
    await duplicate.click();
    await expect(duplicate).toBeHidden();
    await button.click();
    await expect(duplicate).toBeVisible();
    await page.getByRole("heading", { level: 1 }).click();
    await expect(duplicate).toBeHidden();
    await button.click();
    await expect(duplicate).toBeVisible();
    await page.mouse.wheel(0, 200);
    await expect(duplicate).toBeHidden();
  });
});

test("the alternatives of a button open next to it", async ({ page }) => {
  const part = await example(page, "split-button");
  await part.getByRole("button", { name: "More options" }).click();
  await expect(part.getByRole("button", { name: "Save as a draft" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(part.getByRole("button", { name: "Save as a draft" })).toBeHidden();
  await expect(part.getByRole("button", { name: "More options" })).toBeFocused();
});

test("the help opens and closes", async ({ page }) => {
  const part = await example(page, "help");
  await part.getByRole("button", { name: "About the delivery" }).click();
  await expect(part.getByText("Working days, from the next one.")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(part.getByText("Working days, from the next one.")).toBeHidden();
});

test("keyboard shortcuts work, except while someone types", async ({ page }) => {
  const part = await example(page, "shortcuts");
  const city = part.getByRole("textbox", { name: "City" });
  const theme = page.locator("html");
  await city.focus();
  await page.keyboard.press("t");
  await expect(city).toHaveValue("t");
  await expect(theme).not.toHaveAttribute("data-theme");
  await city.blur();
  await page.keyboard.press("t");
  await expect(theme).toHaveAttribute("data-theme", "dark");

  await page.keyboard.press("?");
  const list = page.getByRole("dialog");
  await expect(list).toContainText("All the components");
  await list.getByRole("switch").click();
  await page.keyboard.press("Escape");
  await expect(list).toBeHidden();
  await page.keyboard.press("t");
  await expect(theme).toHaveAttribute("data-theme", "dark");
  // It is remembered.
  await open(page, page.url());
  await page.keyboard.press("t");
  await expect(theme).toHaveAttribute("data-theme", "dark");
});

test("a shortcut goes to a field, without writing in it", async ({ page }) => {
  const part = await example(page, "shortcuts");
  const city = part.getByRole("textbox", { name: "City" });
  await page.keyboard.press("c");
  await expect(city).toBeFocused();
  await expect(city).toHaveValue("");
});

test("copies the text and says so", async ({ page, context, browserName }) => {
  test.skip(browserName !== "chromium", "only Chromium can be given permission to read what was copied");
  await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  const part = await example(page, "copy-text");
  await part.getByRole("button", { name: "Copy" }).click();
  await expect(toast(page, "Copied")).toBeVisible();
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe("https://example.com/invitation/7f3a");
});

test("without permission to copy, the text is left selected", async ({ page }) => {
  await page.addInitScript(() => {
    navigator.clipboard.writeText = () => Promise.reject(new Error("not allowed"));
  });
  const part = await example(page, "copy-text");
  await part.getByRole("button", { name: "Copy" }).click();
  await expect.poll(() => page.evaluate(() => String(getSelection()))).toBe("https://example.com/invitation/7f3a");
});

test.describe("light and dark", () => {
  const background = (page) => page.evaluate(() => getComputedStyle(document.body).backgroundColor);

  test("what is chosen is remembered, and the same as the system isn't", async ({ page }) => {
    const part = await example(page, "theme-button");
    const [html, button] = [page.locator("html"), part.getByRole("button")];
    const light = await background(page);
    await button.click();
    await expect(html).toHaveAttribute("data-theme", "dark");
    expect(await background(page)).not.toBe(light);
    await open(page, "/docs");
    await expect(html).toHaveAttribute("data-theme", "dark");
    expect(await background(page)).not.toBe(light);
    await page.getByRole("banner").getByRole("button", { name: "light and dark" }).click();
    await expect(html).not.toHaveAttribute("data-theme");
    expect(await background(page)).toBe(light);
    await open(page, "/docs");
    await expect(html).not.toHaveAttribute("data-theme");
  });

  test("follows the system until someone chooses", async ({ page }) => {
    await open(page, "/");
    const light = await background(page);
    await page.emulateMedia({ colorScheme: "dark" });
    expect(await background(page)).not.toBe(light);
    await page.getByRole("banner").getByRole("button", { name: "light and dark" }).click();
    await expect(page.locator("html")).toHaveAttribute("data-theme", "light");
    expect(await background(page)).toBe(light);
  });
});

test("a vote can be given, changed and taken back", async ({ page }) => {
  await page.clock.install();
  const part = await example(page, "vote-buttons");
  const group = part.getByRole("group", { name: "Was this useful?" });
  const [yes, no] = ["Yes", "No"].map((name) => group.getByRole("button", { name }));
  const isSaved = async (vote) => {
    await expect(group).toHaveAttribute("data-saved", vote);
    await arrived(page);
  };
  await yes.click();
  await expect(yes).toHaveAttribute("aria-pressed", "true");
  await expect(yes).toContainText("13");
  await isSaved("yes");
  await no.click();
  await expect(yes).toContainText("12");
  await expect(no).toContainText("4");
  await isSaved("no");
  // Any sooner, it would be the second click of a double one.
  await page.clock.fastForward(1000);
  await no.click();
  await expect(no).toHaveAttribute("aria-pressed", "false");
  await expect(no).toContainText("3");
  await isSaved("");
});

test.describe("with a server that fails", () => {
  test.use({ failing: true });

  test("a vote goes back, and says so", async ({ page }) => {
    const part = await example(page, "vote-buttons");
    await page.route("/votes/like", (route) => route.fulfill({ status: 500 }));
    const like = part.getByRole("button", { name: "Like" });
    await like.click();
    await expect(page.locator("#toasts .danger")).toBeVisible();
    await expect(like).toHaveAttribute("aria-pressed", "false");
    await expect(like).toContainText("41");
  });
});

test("goes back to the top", async ({ page }) => {
  await page.setViewportSize({ width: 800, height: 300 });
  await example(page, "back-to-top");
  const button = page.locator(".back-to-top");
  await expect(button).toBeHidden();
  await page.evaluate(() => scrollTo(0, document.body.scrollHeight));
  await button.click();
  await expect(button).toBeHidden();
  await expect.poll(() => page.evaluate(() => scrollY)).toBe(0);
  await expect(page.getByRole("main")).toBeFocused();
});

test.describe("the search of every page", () => {
  test("goes to what is chosen with the arrows", async ({ page }) => {
    await open(page, "/");
    await page.keyboard.press("Control+k");
    const search = page.getByRole("dialog").getByRole("combobox");
    await expect(search).toBeFocused();
    await search.pressSequentially("editable");
    const option = page.getByRole("option", { name: "EditableTable", exact: true });
    await expect(option).toBeVisible();
    await page.keyboard.press("ArrowDown");
    await expect(option).toHaveAttribute("aria-selected", "true");
    await expect(search).toHaveAttribute("aria-activedescendant", await option.getAttribute("id"));
    await page.keyboard.press("Enter");
    await expect(page).toHaveURL("/components/editable-table");
  });

  test("closes with Escape and by pressing outside", async ({ page }) => {
    await open(page, "/");
    const button = page.getByRole("banner").getByRole("button", { name: "Go to…" });
    const dialog = page.locator("#quick-search");
    await button.click();
    await expect(dialog).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(dialog).toBeHidden();
    await expect(button).toBeFocused();
    await button.click();
    await expect(dialog).toBeVisible();
    await page.mouse.click(5, 500);
    await expect(dialog).toBeHidden();
  });
});

test("on a phone, the menu of the page opens and closes", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await open(page, "/");
  const button = page.getByRole("banner").getByRole("button", { name: "Menu" });
  const guide = page.getByRole("banner").getByRole("link", { name: "Guide" });
  await expect(guide).toBeHidden();
  await button.click();
  await expect(button).toHaveAttribute("aria-expanded", "true");
  await expect(guide).toBeVisible();
  await button.click();
  await expect(guide).toBeHidden();
});
