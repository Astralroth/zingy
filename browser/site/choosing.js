import { example, expect, sent, test } from "../test.js";

test.describe("a field with a search", () => {
  test("chooses with the arrows, and sends the value", async ({ page }) => {
    const part = await example(page, "autocomplete");
    const input = part.getByRole("combobox", { name: "Customer" });
    await input.pressSequentially("o");
    const options = part.getByRole("option");
    await expect(options.first()).toBeVisible();
    await expect(input).toHaveAttribute("aria-expanded", "true");
    const names = await options.allTextContents();
    await page.keyboard.press("ArrowUp");
    await expect(options.last()).toHaveAttribute("aria-selected", "true");
    await page.keyboard.press("ArrowDown");
    await expect(options.first()).toHaveAttribute("aria-selected", "true");
    await page.keyboard.press("Enter");
    await expect(input).toHaveValue(names[0]);
    await expect(input).toHaveAttribute("aria-expanded", "false");
    expect(await sent(part, "customer")).toEqual(["7"]);
  });

  test("Escape closes it, and what isn't an option doesn't stay", async ({ page }) => {
    const part = await example(page, "autocomplete");
    const input = part.getByRole("combobox", { name: "Customer" });
    await input.pressSequentially("Lu");
    await expect(part.getByRole("option", { name: "Luis Soto" })).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(part.getByRole("option")).toHaveCount(0);
    await expect(input).toHaveValue("Lu");
    await input.blur();
    await expect(input).toHaveValue("");
    expect(await sent(part, "customer")).toEqual([""]);
  });

  test("several can be chosen with the mouse, each one once", async ({ page }) => {
    const part = await example(page, "autocomplete");
    const input = part.getByRole("combobox", { name: "Several people" });
    for (const [typed, name] of [["Eva", "Eva Díaz"], ["Ana", "Ana Rojas"]]) {
      await input.pressSequentially(typed);
      await part.getByRole("option", { name }).click();
      await expect(input).toHaveValue("");
      await expect(input).toBeFocused();
    }
    await expect(part.getByRole("listitem")).toHaveCount(2);
    expect(await sent(part, "person")).toEqual(["7", "1"]);
    await part.getByRole("button", { name: "Remove Ana Rojas" }).click();
    expect(await sent(part, "person")).toEqual(["1"]);
    await expect(input).toBeFocused();
  });
});

test("choosing a whole row or column of a grid", async ({ page }) => {
  const part = await example(page, "choice-grid");
  const box = (name) => part.getByRole("checkbox", { name, exact: true });
  await expect(box("All: Guest")).toBeChecked({ indeterminate: true });
  await box("All: Guest").click();
  await expect(box("Edit, Guest")).toBeChecked();
  await expect(box("All: Edit")).toBeChecked();
  await box("All: Administrator").click();
  await expect(box("Edit, Administrator")).not.toBeChecked();
  await expect(box("Read, Administrator")).toBeChecked();
  await expect(box("All: Edit")).toBeChecked({ indeterminate: true });
});

test("options go from one list to the other", async ({ page }) => {
  const part = await example(page, "transfer-list");
  const [available, chosen] = ["Available", "Chosen"].map((name) => part.getByRole("group", { name }));
  expect(await sent(part, "member")).toEqual(["1"]);
  // Without its accent, it is found all the same.
  await available.getByRole("searchbox").fill("diaz");
  await expect(available.getByRole("listitem")).toHaveText([/Eva Díaz/]);
  await available.getByRole("checkbox", { name: "Eva Díaz" }).check();
  await available.getByRole("button", { name: "Choose" }).click();
  await expect(chosen.getByRole("listitem")).toHaveText([/Ana Rojas/, /Eva Díaz/]);
  await expect(part.getByRole("status")).toContainText("1");
  expect((await sent(part, "member")).sort()).toEqual(["1", "3"]);
  // With two clicks, the other way. As fast as a person: with no time between them, WebKit moves the
  // page to show what had the focus, and the second one falls out.
  await chosen.getByText("Ana Rojas").dblclick({ delay: 40 });
  await expect(chosen.getByRole("listitem")).toHaveText([/Eva Díaz/]);
  expect(await sent(part, "member")).toEqual(["3"]);
});

test.describe("a list in order", () => {
  const order = (part) => sent(part, "step");

  test("changes with the keyboard, and says it", async ({ page }) => {
    const part = await example(page, "sortable-list");
    const down = part.getByRole("button", { name: "Down: Ask for prices" });
    await down.focus();
    await page.keyboard.press("Enter");
    expect(await order(part)).toEqual(["2", "1", "3"]);
    await expect(part.getByRole("status")).toContainText("Ask for prices");
    await expect(down).toBeFocused();
    await page.keyboard.press("Enter");
    expect(await order(part)).toEqual(["2", "3", "1"]);
    await expect(down).toHaveAttribute("aria-disabled", "true");
    await page.keyboard.press("Enter");
    expect(await order(part)).toEqual(["2", "3", "1"]);
  });

  test("changes by dragging", async ({ page }) => {
    const part = await example(page, "sortable-list");
    const items = part.getByRole("listitem");
    const middle = async (locator) => {
      const { x, y, width, height } = await locator.boundingBox();
      return [x + width / 2, y + height / 2];
    };
    await page.mouse.move(...(await middle(items.first().locator(".handle"))));
    await page.mouse.down();
    const [x, y] = await middle(items.last());
    await page.mouse.move(x, y + 10, { steps: 5 });
    await page.mouse.up();
    expect(await order(part)).toEqual(["2", "3", "1"]);
    await expect(part.getByRole("status")).toContainText("Ask for prices");
  });
});

test("a slider says its value", async ({ page }) => {
  const part = await example(page, "slider");
  const slider = part.getByRole("slider");
  await slider.focus();
  await page.keyboard.press("ArrowRight");
  await expect(part.getByText("45%")).toBeVisible();
  await expect(slider).toHaveAttribute("aria-valuetext", "45%");
});
