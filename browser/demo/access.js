// The main pages of the demo as axe sees them, with their windows and their errors, and what is
// said of each thing.
import { arrived, expect, open, test, toast } from "../test.js";
import { expectNoProblems, looksDifferent, problemsIn, schemes } from "../access.js";

for (const colorScheme of schemes) {
  test.describe(colorScheme, () => {
    test.use({ colorScheme });

    test("every page of the menu, and the others", async ({ page }) => {
      test.slow();
      await open(page, "/requests");
      const links = page.getByRole("navigation", { name: "Main" }).getByRole("link");
      const urls = await links.evaluateAll((all) => all.map((a) => a.getAttribute("href")));
      const request = await page.locator('main a[href^="/requests/"]').evaluateAll((all) =>
        all.map((a) => a.getAttribute("href")).find((url) => /^\/requests\/\d+$/.test(url)));
      const problems = [];
      const others = ["/requests/board", "/requests/calendar", "/account", "/components/orders?number=1"];
      for (const url of [...urls, ...others, ...(request ? [request] : [])]) {
        await open(page, url);
        problems.push(...(await problemsIn(page, url)));
      }
      expect(problems).toEqual([]);
    });

    const windows = [["/customers", "New customer"], ["/customers", "Import"], ["/users", "New user"],
      ["/categories", "New category"], ["/requests", "New request"]];
    test("the windows to add things, empty and with errors", async ({ page }) => {
      test.slow();
      for (const [url, name] of windows) {
        await open(page, url);
        await page.getByRole("button", { name, exact: true }).click();
        const dialog = page.locator("#modal dialog[open]");
        await expect(dialog).toBeVisible();
        await arrived(page);
        const problems = await problemsIn(page, name);
        // Without the checks of the browser, to see the errors of the server.
        await dialog.locator("form").evaluate((form) => (form.noValidate = true));
        await dialog.locator("[type=submit]").click();
        await expect(dialog.locator("[aria-invalid=true]").first()).toBeVisible();
        await arrived(page);
        problems.push(...(await problemsIn(page, `${name}, with errors`)));
        expect(problems).toEqual([]);
      }
    });
  });
}

test("signing in, without an account", async ({ browser, baseURL }) => {
  for (const colorScheme of schemes) {
    const context = await browser.newContext({ baseURL, colorScheme, storageState: { cookies: [], origins: [] } });
    const page = await context.newPage();
    await open(page, "/login");
    await expectNoProblems(page);
    await page.getByLabel("Email").fill("nobody@example.com");
    await page.getByLabel("Password", { exact: true }).fill("not this one at all");
    await page.keyboard.press("Enter");
    await expect(page.getByRole("alert")).toBeVisible();
    await arrived(page);
    await expectNoProblems(page);
    await context.close();
  }
});

test("each column says how it is sorted", async ({ page }) => {
  await open(page, "/customers");
  // As it comes, it is by name.
  await expect(page.getByRole("columnheader", { name: "Name" })).toHaveAttribute("aria-sort", "ascending");
  const header = page.getByRole("columnheader", { name: "Email" });
  await expect(header).not.toHaveAttribute("aria-sort");
  await header.getByRole("link").press("Enter");
  await expect(header).toHaveAttribute("aria-sort", "ascending");
  await arrived(page);
  await header.getByRole("link").press("Enter");
  await expect(header).toHaveAttribute("aria-sort", "descending");
  // The arrow is only for the eyes.
  await expect(header).toHaveAccessibleName("Email");
  await expect(header.getByRole("link")).toBeFocused();
});

test("the errors of a window are said by their fields, and it gives the focus back", async ({ page }) => {
  await open(page, "/customers");
  const button = page.getByRole("button", { name: "New customer" });
  await button.press("Enter");
  const dialog = page.getByRole("dialog", { name: "New customer" });
  const email = dialog.getByLabel("Email");
  await dialog.getByLabel("Name").fill("Someone");
  await arrived(page);
  await email.fill("someone@example");
  await page.keyboard.press("Enter");
  await expect(email).toBeFocused();
  await expect(email).toHaveAttribute("aria-invalid", "true");
  await expect(email).toHaveAccessibleDescription(/\S/);
  await arrived(page);
  await page.keyboard.press("Escape");
  // With something to lose, it asks first.
  const question = page.getByRole("alertdialog");
  await expect(question).toHaveAccessibleName(/\S/);
  await question.locator("[value=ok]").press("Enter");
  await expect(dialog).toHaveCount(0);
  await expect(button).toBeFocused();
});

test("whoever only uses the keyboard adds a category", async ({ page }) => {
  const name = `Keys ${Date.now()}`;
  await open(page, "/categories");
  await page.keyboard.press("Tab");
  await expect(page.locator(".skip")).toBeFocused();
  await page.keyboard.press("Enter");
  await page.keyboard.press("Tab");
  await expect(page.getByRole("button", { name: "New category" })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("dialog").getByLabel("Name")).toBeFocused();
  await arrived(page);
  await page.keyboard.type(name);
  await page.keyboard.press("Enter");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(toast(page, name)).toBeVisible();
});

test.describe("with the colors of the system", () => {
  // As in `site/seeing.js`, for the pictures in WebKit.
  test.use({ contextOptions: { forcedColors: "active" }, bypassCSP: true });

  test("the view chosen and the order are seen", async ({ page }) => {
    await open(page, "/requests");
    const views = page.locator(".views").first();
    expect(await looksDifferent(views, (elt) => elt.querySelector("[aria-current]").removeAttribute("aria-current"))).toBe(true);
    await open(page, "/customers");
    await expect(page.locator("[aria-sort]")).toHaveCount(1);
    expect(await looksDifferent(page.locator("thead"), (elt) => elt.querySelector("[aria-sort]").removeAttribute("aria-sort"))).toBe(true);
  });
});
