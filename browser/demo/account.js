import { arrived, expect, open, person, test } from "../test.js";

// Nobody has signed in yet: closing the session of the others would leave them outside.
test.use({ storageState: { cookies: [], origins: [] } });

test("someone signs in where they were going, and signs out", async ({ page }) => {
  await open(page, "/customers");
  await expect(page).toHaveURL(/\/login\?next=/);
  const [email, password] = ["Email", "Password"].map((name) => page.getByLabel(name, { exact: true }));
  await email.fill(person.email);
  await password.fill("not the password");
  // In sight, to see that it is hidden again before it is sent.
  await page.getByRole("button", { name: "Show" }).click();
  await password.press("Enter");
  await expect(page.getByText("Wrong email or password.")).toBeVisible();
  await expect(email).toHaveValue(person.email);
  await expect(password).toHaveValue("");
  await expect(password).toHaveAttribute("type", "password");
  await arrived(page);
  await password.fill(person.password);
  await password.press("Enter");
  await expect(page.getByRole("heading", { name: "Customers", level: 1 })).toBeVisible();
  await expect(page).toHaveURL("/customers");

  await page.getByRole("button", { name: "Sign out" }).click();
  await expect(page).toHaveURL(/\/login/);
  // What was private isn't in the browser any more.
  await page.goBack();
  await expect(page).toHaveURL(/\/login/);
  await open(page, "/customers");
  await expect(page).toHaveURL(/\/login/);
});

test("a session closed in another page goes to sign in, and back", async ({ page, context }) => {
  await open(page, "/login");
  await page.getByLabel("Email").fill(person.email);
  await page.getByLabel("Password", { exact: true }).fill(person.password);
  await page.getByRole("button", { name: "Sign in" }).click();
  await expect(page.getByRole("button", { name: "Sign out" })).toBeVisible();
  await open(page, "/categories");
  await context.clearCookies();
  await page.getByRole("button", { name: "New category" }).click();
  await expect(page).toHaveURL(/\/login\?next=%2Fcategories/);
});
