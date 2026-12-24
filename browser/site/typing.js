import { example, expect, sent, test } from "../test.js";

test("a password is seen and hidden", async ({ page }) => {
  const part = await example(page, "field");
  const password = part.getByLabel("Password", { exact: true });
  await password.fill("a secret");
  await part.getByRole("button", { name: "Show" }).click();
  await expect(password).toHaveAttribute("type", "text");
  await part.getByRole("button", { name: "Hide" }).click();
  await expect(password).toHaveAttribute("type", "password");
  await expect(password).toHaveValue("a secret");
});

// The rest of what it does is in `demo/components.js`.
test("says how strong a password is", async ({ page }) => {
  const part = await example(page, "password-strength");
  await part.getByLabel("New password").fill("abc123");
  await expect(part.locator("meter")).toBeVisible();
});

test("counts what is typed", async ({ page }) => {
  const part = await example(page, "text-area");
  await part.getByRole("textbox").fill("Four");
  await expect(part.getByText("4 / 200")).toBeVisible();
});

test("the buttons of a number respect its limits", async ({ page }) => {
  const part = await example(page, "number-field");
  const copies = part.getByRole("spinbutton");
  await part.getByRole("button", { name: "More" }).click();
  await expect(copies).toHaveValue("6");
  await copies.fill("1");
  await part.getByRole("button", { name: "Less" }).click();
  await expect(copies).toHaveValue("1");
  await copies.fill("20");
  await part.getByRole("button", { name: "More" }).click();
  await expect(copies).toHaveValue("20");
});

test("an amount is written with separators and sent without them", async ({ page }) => {
  const part = await example(page, "money-field");
  const price = part.getByLabel("Price");
  await expect(price).toHaveValue("1,234.50");
  await price.focus();
  await expect(price).toHaveValue("1234.50");
  await price.fill("98765.4");
  await price.blur();
  await expect(price).toHaveValue("98,765.40");
  expect(await sent(part, "price")).toEqual(["98765.40"]);
  // Pasted with the separators of another country.
  await price.focus();
  await price.fill("1.234.567,89");
  expect(await sent(part, "price")).toEqual(["1234567.89"]);
  for (const wrong of ["twelve", "-5"]) {
    await price.fill(wrong);
    expect(await price.evaluate((field) => field.validity.valid), wrong).toBe(false);
  }
});

test.describe("a text with a fixed form", () => {
  test("puts the separators while it is typed", async ({ page }) => {
    const part = await example(page, "masked-field");
    const phone = part.getByLabel("Phone");
    await phone.pressSequentially("12345678");
    await expect(phone).toHaveValue("+56 9 1234 5678");
    await page.keyboard.press("Backspace");
    await expect(phone).toHaveValue("+56 9 1234 567");
    const rut = part.getByLabel("RUT");
    await rut.pressSequentially("123456785");
    await expect(rut).toHaveValue("12.345.678-5");
  });

  test("understands what is pasted, and corrects in the middle", async ({ page }) => {
    const part = await example(page, "masked-field");
    const phone = part.getByLabel("Phone");
    await phone.fill("+56 9 8765 4321");
    await expect(phone).toHaveValue("+56 9 8765 4321");
    await phone.fill("56987654321");
    await expect(phone).toHaveValue("+56 9 8765 4321");
    const code = part.getByLabel("Product code");
    await expect(code).toHaveValue("AB-1234");
    await code.focus();
    await code.evaluate((field) => field.setSelectionRange(4, 4));
    await page.keyboard.press("Backspace");
    await page.keyboard.type("9");
    await expect(code).toHaveValue("AB-9234");
    expect(await code.evaluate((field) => field.selectionStart)).toBe(4);
  });
});

test("a code only takes its digits", async ({ page }) => {
  const part = await example(page, "code-field");
  const code = part.getByRole("textbox");
  await code.fill("12 34-56 78");
  await expect(code).toHaveValue("123456");
});

test.describe("labels", () => {
  test("are added with a comma or Enter, without repeating them", async ({ page }) => {
    const part = await example(page, "tags-field");
    const input = part.getByRole("combobox", { name: "Labels" });
    await input.pressSequentially("Heavy,");
    expect(await sent(part, "tag")).toEqual(["Fragile", "Office", "Heavy", ""]);
    await input.pressSequentially("fragile");
    await page.keyboard.press("Enter");
    await expect(part.getByRole("status")).toContainText("fragile");
    await expect(part.getByRole("listitem")).toHaveCount(3);
    await input.fill("one, two, three,");
    await expect(part.getByRole("listitem")).toHaveCount(5);
    await expect(input).toHaveValue("three");
    await expect(part.getByRole("status")).toContainText("5");
  });

  test("are removed with the keyboard", async ({ page }) => {
    const part = await example(page, "tags-field");
    const input = part.getByRole("combobox", { name: "Labels" });
    await input.focus();
    await page.keyboard.press("Backspace");
    await expect(part.getByRole("button", { name: "Remove Office" })).toBeFocused();
    await page.keyboard.press("Delete");
    await expect(part.getByRole("listitem")).toHaveText([/Fragile/]);
    await expect(input).toBeFocused();
  });
});

test.describe("a text that changes in its place", () => {
  test("saves with Enter, and the focus goes back to it", async ({ page }) => {
    const part = await example(page, "inline-edit");
    await part.getByRole("button", { name: "Desk lamp" }).click();
    const input = part.getByRole("textbox");
    await expect(input).toBeFocused();
    await input.fill("Floor lamp");
    await page.keyboard.press("Enter");
    const saved = part.getByRole("button", { name: "Floor lamp" });
    await expect(saved).toBeVisible();
    await expect(saved).toBeFocused();
  });

  test("Escape leaves it as it was, and an error keeps it open", async ({ page }) => {
    const part = await example(page, "inline-edit");
    const value = part.getByRole("button", { name: "Desk lamp" });
    const input = part.getByRole("textbox");
    await value.click();
    await input.fill("Something else");
    await page.keyboard.press("Escape");
    await expect(value).toBeFocused();
    await value.click();
    await expect(input).toHaveValue("Desk lamp");
    await input.fill(" ");
    await page.keyboard.press("Enter");
    await expect(part.getByText("Enter a name.")).toBeVisible();
    await expect(input).toHaveAttribute("aria-invalid", "true");
  });
});

test("a signature is drawn, sent and cleared", async ({ page }) => {
  const part = await example(page, "signature-field");
  const pad = part.getByRole("img");
  const { x, y } = await pad.boundingBox();
  expect(await sent(part, "signature")).toEqual([""]);
  await page.mouse.move(x + 20, y + 20);
  await page.mouse.down();
  await page.mouse.move(x + 90, y + 60, { steps: 4 });
  await page.mouse.up();
  const [drawn] = await sent(part, "signature");
  expect(drawn).toMatch(/^data:image\/png;base64,/);
  await part.getByRole("button", { name: "Clear" }).click();
  expect(await sent(part, "signature")).toEqual([""]);
});
