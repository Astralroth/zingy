import { arrived, example, expect, open, test, toast } from "../test.js";

test("choosing rows of a table", async ({ page }) => {
  const part = await example(page, "table");
  const box = (name) => part.getByRole("checkbox", { name });
  const order = part.getByRole("button", { name: "Order" });
  await expect(order).toBeHidden();
  await box("Select the desk").check();
  await expect(order).toBeVisible();
  await expect(part.locator(".selection strong")).toHaveText("1");
  await expect(box("Select all")).toBeChecked({ indeterminate: true });
  await box("Select all").click();
  await expect(box("Select the lamp")).toBeChecked();
  await expect(part.locator(".selection strong")).toHaveText("3");
  await box("Select all").click();
  await expect(box("Select the desk")).not.toBeChecked();
  await expect(order).toBeHidden();
});

test("the columns that were hidden stay so", async ({ page }) => {
  const part = await example(page, "table");
  const area = part.getByRole("columnheader", { name: "Area" });
  await part.getByRole("button", { name: "Columns" }).click();
  const choice = part.getByRole("checkbox", { name: "Area" });
  await choice.uncheck();
  await expect(area).toBeHidden();
  await expect(part.getByRole("cell", { name: "Systems" })).toBeHidden();
  await expect(part.getByRole("cell", { name: "108" })).toBeVisible();
  await open(page, page.url());
  await expect(part.getByRole("columnheader", { name: "Stock" })).toBeVisible();
  await expect(area).toBeHidden();
  await part.getByRole("button", { name: "Columns" }).click();
  await choice.check();
  await expect(area).toBeVisible();
});

test("another page of a list keeps the keyboard there", async ({ page }) => {
  const part = await example(page, "pagination");
  await part.getByRole("link", { name: "Next" }).focus();
  await page.keyboard.press("Enter");
  await expect(part.getByText("4 / 12")).toBeVisible();
  await expect(part.locator(":focus")).toHaveCount(1);
});

test("removing a filter changes its form", async ({ page }) => {
  const part = await example(page, "active-filters");
  const fields = () => part.locator("#filters input").evaluateAll((all) => all.map(({ value }) => value));
  await part.getByRole("button", { name: "Remove the filter: lamp" }).click();
  expect(await fields()).toEqual(["", "it"]);
  await part.getByRole("button", { name: "Clear all" }).click();
  expect(await fields()).toEqual(["", ""]);
});

test("the filters at the side are sent at once", async ({ page }) => {
  const part = await example(page, "facets");
  const request = page.waitForRequest(/\/products/);
  await part.getByRole("checkbox", { name: /People/ }).check();
  expect(new URL((await request).url()).searchParams.getAll("area")).toEqual(["it", "hr"]);
});

test("more of a list arrives, and the focus goes to the first new one", async ({ page }) => {
  const part = await example(page, "load-more");
  const more = part.getByRole("button", { name: "Show more" });
  await more.focus();
  await page.keyboard.press("Enter");
  await expect(part.getByText("Item 4")).toBeFocused();
  await arrived(page);
  await more.click();
  await expect(part.getByText("Item 9")).toBeVisible();
  await arrived(page);
  await more.click();
  await expect(part.getByText("Item 12")).toBeVisible();
  await expect(more).toHaveCount(0);
});

test("rows inside rows open and close", async ({ page }) => {
  const part = await example(page, "tree-table");
  const [button, cash] = [part.getByRole("button", { name: "Assets" }), part.getByRole("row", { name: /Cash/ })];
  await expect(cash).toBeVisible();
  await button.click();
  await expect(button).toHaveAttribute("aria-expanded", "false");
  await expect(cash).toBeHidden();
  await expect(part.getByRole("row", { name: /Debts/ })).toBeVisible();
  await button.focus();
  await page.keyboard.press("Enter");
  await expect(cash).toBeVisible();
});

test("finds questions by their words, and opens the one in the address", async ({ page }) => {
  const part = await example(page, "faq-list");
  await part.getByRole("searchbox").fill("PHONES work");
  await expect(part.getByText("Does it work on phones?")).toBeVisible();
  await expect(part.getByText("How do I change my password?")).toBeHidden();
  await part.getByRole("searchbox").fill("nothing like this");
  await expect(part.getByText("Does it work on phones?")).toBeHidden();
  await expect(part.getByRole("status")).not.toBeEmpty();
  // With a search that hides it, it appears all the same.
  await page.evaluate(() => (location.hash = "phones"));
  await expect(part.getByText("Yes, from 360 pixels wide.")).toBeVisible();
});

test.describe("tasks", () => {
  test("are added, finished and deleted", async ({ page }) => {
    const part = await example(page, "todo-list");
    const status = part.getByRole("status");
    await expect(status).toHaveText("1 left");
    const input = part.getByRole("textbox", { name: "New task" });
    await input.fill("Water the plants");
    await page.keyboard.press("Enter");
    await expect(part.getByRole("listitem")).toHaveCount(3);
    await expect(input).toHaveValue("");
    await expect(input).toBeFocused();
    await expect(status).toHaveText("2 left");
    await arrived(page);
    await part.getByRole("checkbox", { name: "Water the plants" }).check();
    await expect(status).toHaveText("1 left");
    const remove = part.getByRole("button", { name: "Delete: Call the supplier" });
    await remove.focus();
    await page.keyboard.press("Enter");
    await expect(part.getByRole("listitem")).toHaveCount(2);
    await expect(part.getByRole("checkbox", { name: "Water the plants" })).toBeFocused();
    await expect(status).not.toContainText("left");
  });

  test("say what is wrong with a new one", async ({ page }) => {
    const part = await example(page, "todo-list");
    const input = part.getByRole("textbox", { name: "New task" });
    await input.fill("   ");
    await page.keyboard.press("Enter");
    await expect(part.getByRole("alert")).toHaveText("Enter what has to be done.");
    await expect(input).toHaveAttribute("aria-invalid", "true");
    await expect(part.getByRole("listitem")).toHaveCount(2);
  });

  test.describe("with a server that fails", () => {
    test.use({ failing: true });

    test("go back to what is saved", async ({ page }) => {
      const part = await example(page, "todo-list");
      await page.route("/tasks/2", (route) => route.fulfill({ status: 500 }));
      const box = part.getByRole("checkbox", { name: "Call the supplier" });
      await box.click();
      await expect(page.locator("#toasts .danger")).toBeVisible();
      await expect(box).not.toBeChecked();
      await expect(part.getByRole("status")).toHaveText("1 left");
    });
  });
});

test("a link that only a real application has says so", async ({ page }) => {
  const part = await example(page, "facets");
  await part.getByRole("link", { name: /Up to/ }).click();
  await expect(toast(page, "nothing was saved")).toBeVisible();
});
