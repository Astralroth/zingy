import { arrived, example, expect, test, toast } from "../test.js";

test("a form comes back with its error and what was typed", async ({ page }) => {
  const part = await example(page, "hx-form");
  const [name, text] = ["Name", "Message"].map((label) => part.getByRole("textbox", { name: label }));
  await name.fill("Ana");
  await part.getByRole("button", { name: "Send" }).click();
  await expect(part.getByText("Write something first.")).toBeVisible();
  await expect(name).toHaveValue("Ana");
  await expect(text).toHaveAttribute("aria-invalid", "true");
  await expect(text).toHaveAccessibleDescription(/Write something first\./);
  await arrived(page);
  await text.fill("Hello");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await expect(toast(page, "Thank you, Ana.")).toBeVisible();
  await expect(name).toHaveValue("");
});

// While it is sent its button is disabled, and the browser takes the focus away from it.
const answerLater = (page, part, url) =>
  page.route(url, async (route) => {
    await expect(part.locator("button:focus")).toHaveCount(0);
    await route.continue();
  });

test("after an error, the keyboard goes on from the form", async ({ page }) => {
  const part = await example(page, "hx-form");
  await answerLater(page, part, "/messages");
  await part.getByRole("textbox", { name: "Name" }).fill("Ana");
  await part.getByRole("button", { name: "Send" }).focus();
  await page.keyboard.press("Enter");
  await expect(part.getByText("Write something first.")).toBeVisible();
  await expect(part.locator(":focus")).toHaveCount(1);
  // The first one is its first field.
  await page.keyboard.press("Tab");
  await expect(part.getByRole("textbox", { name: "Name" })).toBeFocused();
});

test("after sending a form that stays, the keyboard goes on from its button", async ({ page }) => {
  const part = await example(page, "editable-table");
  await answerLater(page, part, "/prices");
  await part.getByRole("textbox", { name: "Price: Desk lamp" }).fill("12");
  const button = part.getByRole("button", { name: /^Save/ });
  await button.focus();
  await page.keyboard.press("Enter");
  await expect(toast(page, "nothing was saved")).toBeVisible();
  await expect(button).toBeFocused();
});

test.describe("a form in steps", () => {
  test("doesn't go on without what is needed, and sends at the end", async ({ page }) => {
    const part = await example(page, "wizard");
    const [next, back, save] = ["Next", "Back", "Save"].map((name) => part.getByRole("button", { name }));
    const steps = part.getByRole("list").getByRole("listitem");
    await expect(back).toBeHidden();
    await expect(save).toBeHidden();
    await next.click();
    await expect(steps.nth(0)).toHaveAttribute("aria-current", "step");
    await part.getByLabel("Name of the party").fill("New Year");
    // Enter doesn't send it yet: it goes to the next step.
    await page.keyboard.press("Enter");
    await expect(steps.nth(1)).toHaveAttribute("aria-current", "step");
    await expect(part.getByLabel("It starts")).toBeVisible();
    await expect(part.locator("legend:focus")).toHaveText("When");
    await part.getByLabel("It starts").fill("2026-12-31T21:00");
    await next.click();
    await expect(next).toBeHidden();
    await back.click();
    await expect(part.getByLabel("It starts")).toHaveValue("2026-12-31T21:00");
    await next.click();
    await part.getByLabel("Notes").fill("Bring music");
    const request = page.waitForRequest("/parties");
    // It ignores for a moment the second click of a double one on "Next".
    await expect(async () => {
      await save.click();
      await expect(toast(page, "nothing was saved").first()).toBeVisible({ timeout: 300 });
    }).toPass();
    const data = new URLSearchParams((await request).postData());
    expect(Object.fromEntries(data)).toEqual({ name: "New Year", starts: "2027-01-01T00:00Z", notes: "Bring music" });
  });

  test("two quick clicks on Next don't send it", async ({ page }) => {
    const part = await example(page, "wizard");
    let requests = 0;
    page.on("request", (request) => (requests += request.url().endsWith("/parties")));
    const next = part.getByRole("button", { name: "Next" });
    await part.getByLabel("Name of the party").fill("New Year");
    await next.click();
    await part.getByLabel("It starts").fill("2026-12-31T21:00");
    await next.dblclick();
    await expect(part.getByLabel("Notes")).toBeVisible();
    expect(requests).toBe(0);
  });
});

test("rows are added and removed, between their limits", async ({ page }) => {
  const part = await example(page, "repeated-fields");
  const rows = part.getByRole("group", { name: /^Row/ });
  const add = part.getByRole("button", { name: "Add" });
  await add.click();
  await expect(rows).toHaveCount(3);
  const product = rows.nth(2).getByLabel("Product");
  await expect(product).toBeFocused();
  await expect(product).toHaveValue("");
  const ids = await part.locator("[id]").evaluateAll((all) => all.map(({ id }) => id));
  expect(new Set(ids).size).toBe(ids.length);
  await add.click();
  await add.click();
  await expect(add).toBeDisabled();
  await part.getByRole("button", { name: "Remove: Row 1" }).click();
  await expect(rows.first().getByLabel("Product")).toHaveValue("Mouse");
  await expect(rows.first().getByLabel("Product")).toBeFocused();
  await expect(add).toBeEnabled();
  for (let i = 0; i < 3; i++) await part.getByRole("button", { name: "Remove: Row 1" }).click();
  await expect(rows).toHaveCount(1);
  await expect(part.getByRole("button", { name: "Remove: Row 1" })).toBeDisabled();
});

test("a table to edit moves with the keyboard and only sends what changed", async ({ page }) => {
  const part = await example(page, "editable-table");
  const price = (name) => part.getByRole("textbox", { name: `Price: ${name}` });
  await price("Office chair").fill("50");
  await expect(part.getByRole("button", { name: /Save.*1/ })).toBeVisible();
  await page.keyboard.press("Enter");
  await expect(price("Standing desk")).toBeFocused();
  await page.keyboard.press("ArrowDown");
  await expect(price("Desk lamp")).toBeFocused();
  await page.keyboard.press("Shift+Enter");
  await expect(price("Standing desk")).toBeFocused();
  const request = page.waitForRequest("/prices");
  await part.getByRole("button", { name: /Save/ }).click();
  const data = decodeURIComponent((await request).postData());
  expect(data).toContain("50");
  expect(data).toContain("11");
  expect(data).not.toContain("320");
  // As it was, it isn't a change.
  await price("Office chair").fill("45");
  await expect(part.getByRole("button", { name: "Save", exact: true })).toBeVisible();
});
