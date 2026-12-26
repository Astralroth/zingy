// The pages of `zingy::Accounts`, in the order in which someone meets them. They need PostgreSQL:
// see `accounts-server.rs`. In Spanish, to see that nothing depends on the language.
import { arrived, expect, open, person, test } from "../test.js";
import { expectNoProblems, schemes } from "../access.js";

// In light and dark, as they are now: nothing is typed again.
const check = async (page) => {
  for (const colorScheme of schemes) {
    await page.emulateMedia({ colorScheme });
    await expectNoProblems(page);
  }
};
const field = (page, name) => page.getByLabel(name, { exact: true });

test("from the first account to the last page", async ({ page }) => {
  test.slow();
  await open(page, "/login");
  await expect(page.locator("html")).toHaveAttribute("lang", "es");
  await expect(page.getByText(/no hay cuentas/)).toBeVisible();
  await check(page);

  await open(page, `/setup?token=${process.env.ACCOUNTS_TOKEN}`);
  await check(page);
  await field(page, "Nombre").fill(person.name);
  await field(page, "Correo").fill(person.email);
  await field(page, /^Nueva contraseña/).fill(person.password);
  await field(page, "Repite la contraseña").fill("something different");
  await page.keyboard.press("Enter");
  await expect(field(page, "Repite la contraseña")).toHaveAccessibleDescription(/Las contraseñas no coinciden/);
  await arrived(page);
  await check(page);
  await field(page, /^Nueva contraseña/).fill(person.password);
  await field(page, "Repite la contraseña").fill(person.password);
  await page.keyboard.press("Enter");
  await expect(page.getByText(`Hola, ${person.name}.`)).toBeVisible();
  await check(page);

  await open(page, "/account");
  await check(page);
  await page.goto("/invite");
  const link = await page.locator("body").innerText();

  await page.context().clearCookies();
  await open(page, "/login");
  await check(page);
  await field(page, "Correo").fill(person.email);
  await field(page, "Contraseña").fill("not this one at all");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("alert")).toBeVisible();
  await arrived(page);
  await check(page);

  await page.getByRole("link", { name: /Olvidaste/ }).click();
  await expect(page).toHaveURL("/forgot");
  await check(page);
  await field(page, "Correo").fill("nobody@example.com");
  await page.keyboard.press("Enter");
  await expect(page.locator(".alert.success")).toBeVisible();
  await check(page);

  await open(page, link);
  await check(page);
  await open(page, "/password?token=old");
  await check(page);
});
