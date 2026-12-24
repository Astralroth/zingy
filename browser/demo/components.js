// What only the page of components of the demo has.
import { expect, open, test } from "../test.js";

test.beforeEach(async ({ page }) => {
  await open(page, "/components");
  // The tour of that page starts by itself, and everything else waits.
  await expect(page.getByRole("dialog", { name: "Take the tour" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);
});

test("says how strong a password is", async ({ page }) => {
  const form = page.locator("form").filter({ has: page.locator("[data-field=new-secret]") });
  const password = form.getByLabel("New password");
  const meter = form.locator("meter");
  const level = () => meter.evaluate(({ value }) => value);
  await expect(meter).toBeHidden();
  const levels = [];
  for (const text of ["abc123", "correct ho", "correct horse", "correct horse battery"]) {
    await password.fill(text);
    await expect(meter).toBeVisible();
    levels.push(await level());
  }
  expect(levels).toEqual([1, 2, 3, 4]);
  // Long, but easy to guess: repeated, or what is in another field.
  for (const text of ["aaaaaaaaaaaaaaaaaaaaaaaa", "ana.rojas@example.com"]) {
    await password.fill(text);
    expect(await level(), text).toBe(1);
  }
  // For screen readers, once they stop typing.
  await expect(form.getByRole("status")).toHaveText(/Very easy to guess/);
  await password.fill("");
  await expect(meter).toBeHidden();
});

test("a picture that can't be loaded doesn't close its gallery", async ({ page }) => {
  await page.getByRole("link", { name: "A purple circle" }).click();
  const dialog = page.locator("dialog.picture");
  await page.keyboard.press("ArrowRight");
  await expect(dialog).toHaveAccessibleName("One that fails");
  await page.keyboard.press("ArrowRight");
  await expect(dialog).toHaveAccessibleName("A teal circle");
  await dialog.getByRole("button", { name: "Close" }).click();
  await expect(dialog).toHaveCount(0);
});

test("a table to edit comes back with its errors, and still has changes", async ({ page }) => {
  const price = page.getByRole("textbox", { name: "Price: Office chair" });
  const form = page.locator("form").filter({ has: price });
  await price.fill("a lot");
  await form.getByRole("button", { name: /^Save/ }).click();
  await expect(form.getByText("Enter a whole number.")).toBeVisible();
  await expect(price).toHaveValue("a lot");
  await expect(price).toHaveAttribute("aria-invalid", "true");
  await expect(form.getByRole("button", { name: /Save.*1/ })).toBeVisible();
});
