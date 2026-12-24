// Creates the account that the rest of the tests use, with the link that the demo prints.
import { arrived, expect, open, person, test } from "../test.js";

test("creates the first account", async ({ page }) => {
  await open(page, `/setup?token=${process.env.SETUP_TOKEN}`);
  const [password, repeat] = ["New password", "Repeat the password"].map((name) => page.getByLabel(name));
  await page.getByLabel("Name").fill(person.name);
  await page.getByLabel("Email").fill(person.email);
  await password.fill(person.password);
  await repeat.fill("something different");
  await page.getByRole("button", { name: "Create account" }).click();
  await expect(page.getByText("The passwords don't match.")).toBeVisible();
  await expect(repeat).toHaveAttribute("aria-invalid", "true");
  await expect(page.getByLabel("Name")).toHaveValue(person.name);
  await arrived(page);
  await password.fill(person.password);
  await repeat.fill(person.password);
  await page.getByRole("button", { name: "Create account" }).click();
  await expect(page.getByRole("button", { name: "Sign out" })).toBeVisible();
  await page.context().storageState({ path: "test-results/account.json" });
});
