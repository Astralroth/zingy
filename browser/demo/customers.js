import { randomUUID } from "node:crypto";
import { arrived, expect, open, test, toast } from "../test.js";

// Other tests may be changing this list at the same time: each one looks for its own names.
const own = (name) => `${name}-${randomUUID().slice(0, 6)}`;
// To know when another list has taken the place of this one.
const markList = (page) => page.locator("#list").evaluate((list) => (list.dataset.old = ""));
const listReplaced = (page) => expect(page.locator("#list[data-old]")).toHaveCount(0);
const search = async (page, text) => {
  await open(page, "/customers");
  await markList(page);
  await page.getByRole("searchbox").fill(text);
  await listReplaced(page);
  await arrived(page);
};
const row = (page, name) => page.getByRole("row").filter({ hasText: name });
const add = async (page, name) => {
  await page.getByRole("button", { name: "New customer" }).click();
  const dialog = page.getByRole("dialog", { name: "New customer" });
  await dialog.getByLabel("Name").fill(name);
  await arrived(page);
  await dialog.getByLabel("Email").fill("test@example.com");
  await dialog.getByRole("button", { name: "Save" }).click();
  await expect(dialog).toHaveCount(0);
  await expect(row(page, name)).toBeVisible();
  await arrived(page);
};

test("a customer is added, with its errors first, changed and deleted", async ({ page }) => {
  const family = own("Zacarías");
  await search(page, family);
  await expect(page.getByText("No customers match your search.")).toBeVisible();
  const button = page.getByRole("button", { name: "New customer" });
  await button.click();
  const dialog = page.getByRole("dialog", { name: "New customer" });
  const [name, email] = ["Name", "Email"].map((label) => dialog.getByLabel(label));
  await expect(name).toBeFocused();
  await arrived(page);
  await name.fill(`${family} Uno`);
  // The browser takes it for an email, and the server doesn't.
  await email.fill("someone@example");
  await dialog.getByRole("button", { name: "Save" }).click();
  await expect(email).toHaveAttribute("aria-invalid", "true");
  await expect(email).toBeFocused();
  await arrived(page);
  await expect(name).toHaveValue(`${family} Uno`);
  await email.fill("uno@example.com");
  await page.keyboard.press("Enter");
  await expect(dialog).toHaveCount(0);
  await expect(toast(page, `${family} Uno was added.`)).toBeVisible();
  // The list has reloaded with the same search.
  await expect(row(page, `${family} Uno`)).toBeVisible();
  await arrived(page);

  await page.getByRole("button", { name: `Edit ${family} Uno` }).click();
  const edit = page.getByRole("dialog", { name: "Edit customer" });
  await edit.getByLabel("Name").fill(`${family} Dos`);
  await arrived(page);
  await edit.getByRole("button", { name: "Save" }).click();
  await expect(row(page, `${family} Dos`)).toBeVisible();
  await expect(row(page, `${family} Uno`)).toHaveCount(0);
  await arrived(page);

  await page.getByRole("button", { name: `Delete ${family} Dos` }).click();
  await page.getByRole("alertdialog", { name: `Delete ${family} Dos?` }).getByRole("button", { name: "Delete" }).click();
  await expect(toast(page, `${family} Dos was deleted.`)).toBeVisible();
  await expect(page.getByText("No customers match your search.")).toBeVisible();
});

test("a window with changes asks before it closes", async ({ page }) => {
  await open(page, "/customers");
  const button = page.getByRole("button", { name: "New customer" });
  const dialog = page.getByRole("dialog", { name: "New customer" });
  const question = page.getByRole("alertdialog");
  await button.click();
  await expect(dialog).toBeVisible();
  // Nothing to lose.
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  await expect(button).toBeFocused();

  await button.click();
  await dialog.getByLabel("Name").fill("Half written");
  await page.keyboard.press("Escape");
  await expect(question).toBeVisible();
  await question.getByRole("button", { name: "Cancel" }).click();
  await expect(question).toBeHidden();
  await expect(dialog.getByLabel("Name")).toHaveValue("Half written");
  await dialog.getByRole("button", { name: "Close" }).click();
  await question.getByRole("button", { name: "Close without saving" }).click();
  await expect(dialog).toHaveCount(0);
});

test("the list is sorted by a column, both ways", async ({ page }) => {
  // These come with the demo, and nothing changes them.
  await search(page, "customer1");
  const names = () => page.locator("#list tbody tr td:nth-child(3)").allTextContents();
  const email = page.getByRole("columnheader", { name: "Email" });
  for (const [order, sign] of [["ascending", 1], ["descending", -1]]) {
    await email.getByRole("link").click();
    await expect(email).toHaveAttribute("aria-sort", order);
    await arrived(page);
    const found = await names();
    expect(found.length).toBeGreaterThan(2);
    expect(found).toEqual([...found].sort((a, b) => (a < b ? -sign : sign)));
  }
  await expect(page.getByRole("searchbox")).toHaveValue("customer1");
});

test("what someone presses in a list isn't lost if it reloads meanwhile", async ({ page }) => {
  await search(page, "customer1");
  await markList(page);
  await page.route(/sort=email/, async (route) => {
    // As when someone else changes something. Its answer arrives before the other.
    await page.evaluate(() => document.body.dispatchEvent(new CustomEvent("customers-changed", { bubbles: true })));
    await listReplaced(page);
    await route.continue();
  });
  const email = page.getByRole("columnheader", { name: "Email" });
  await email.getByRole("link").click();
  await expect(page).toHaveURL(/sort=email/);
  await expect(email).toHaveAttribute("aria-sort", "ascending");
});

test("a page asked for before a search doesn't replace what it found", async ({ page }) => {
  await open(page, "/customers");
  // The answer of the other page arrives when the search has already ended.
  let go;
  const late = new Promise((done) => (go = done));
  await page.route(/page=2/, async (route) => {
    await late;
    await route.continue();
  });
  await markList(page);
  await page.locator("#list").getByRole("link", { name: "Next" }).click();
  await page.getByRole("searchbox").fill("nobody is called this");
  const nobody = page.getByText("No customers match your search.");
  await expect(nobody).toBeVisible();
  await arrived(page);
  const answer = page.waitForResponse(/page=2/);
  go();
  await (await answer).finished();
  await arrived(page);
  // Time for what must not happen.
  await page.waitForTimeout(300);
  await expect(nobody).toBeVisible();
  await expect(page.getByRole("searchbox")).toHaveValue("nobody is called this");
});

test("a list that reloads on its own doesn't take the focus back", async ({ page }) => {
  await open(page, "/account");
  // Something else of the page, such as a list, asks while the focus is on a button of a form.
  let go;
  const late = new Promise((done) => (go = done));
  await page.route("/late", async (route) => {
    await late;
    await route.fulfill({ body: "<p>New</p>", contentType: "text/html" });
  });
  await page.evaluate(() => {
    const list = document.createElement("div");
    list.id = "other";
    list.setAttribute("hx-get", "/late");
    list.setAttribute("hx-trigger", "changed from:body");
    document.querySelector("main").append(list);
    htmx.process(list);
  });
  const save = page.locator("form button[type=submit]").first();
  await save.focus();
  await page.evaluate(() => document.body.dispatchEvent(new CustomEvent("changed", { bubbles: true })));
  await save.evaluate((button) => button.blur());
  go();
  await expect(page.locator("#other")).toHaveText("New");
  await arrived(page);
  await expect(save).not.toBeFocused();
});

test("several are deleted at once", async ({ page }) => {
  const family = own("Yolanda");
  await search(page, family);
  for (const name of [`${family} Uno`, `${family} Dos`, `${family} Tres`]) await add(page, name);
  await expect(row(page, family)).toHaveCount(3);
  await page.getByRole("checkbox", { name: `Select ${family} Uno` }).check();
  await page.getByRole("checkbox", { name: `Select ${family} Dos` }).check();
  await page.locator(".selection").getByRole("button", { name: "Delete" }).click();
  const question = page.getByRole("alertdialog", { name: "Delete the customers you chose (2)?" });
  await question.getByRole("button", { name: "Delete" }).click();
  await expect(toast(page, "2 customers were deleted.")).toBeVisible();
  await expect(row(page, family)).toHaveCount(1);
  await expect(page.locator(".selection")).toBeHidden();
});

test("what someone changes arrives in the page of another, but not while they type", async ({ page, context }) => {
  const family = own("Ximena");
  await search(page, family);
  const other = await context.newPage();
  await search(other, family);
  await add(page, `${family} Uno`);
  await expect(row(other, `${family} Uno`)).toBeVisible();
  await arrived(other);

  // With a window open, the list below waits.
  await other.getByRole("button", { name: `Edit ${family} Uno` }).click();
  const dialog = other.getByRole("dialog", { name: "Edit customer" });
  await dialog.getByLabel("Name").fill(`${family} Mía`);
  await arrived(other);
  const told = other.evaluate(
    () => new Promise((done) => {
      // The page has already heard of it, and has had time to reload.
      const source = new EventSource(document.querySelector("meta[name=zingy-live]").content);
      let times = 0;
      source.onmessage = () => ++times === 2 && (source.close(), setTimeout(done, 1500));
    }),
  );
  await add(page, `${family} Dos`);
  await expect(row(page, `${family} Dos`)).toBeVisible();
  await told;
  await expect(row(other, `${family} Dos`)).toHaveCount(0);
  await expect(dialog.getByLabel("Name")).toHaveValue(`${family} Mía`);
  await dialog.getByRole("button", { name: "Save" }).click();
  await expect(row(other, `${family} Dos`)).toBeVisible();
  await expect(row(page, `${family} Mía`)).toBeVisible();
});

test("two people change the same one, and the second is told", async ({ page, context }) => {
  const family = own("Wanda");
  await search(page, family);
  await add(page, `${family} Uno`);
  const other = await context.newPage();
  await search(other, family);
  for (const one of [page, other]) await one.getByRole("button", { name: `Edit ${family} Uno` }).click();
  const [first, second] = [page, other].map((one) => one.getByRole("dialog", { name: "Edit customer" }));
  for (const dialog of [first, second]) await expect(dialog).toBeVisible();
  for (const one of [page, other]) await arrived(one);
  await first.getByLabel("Name").fill(`${family} Dos`);
  await first.getByRole("button", { name: "Save" }).click();
  await expect(first).toHaveCount(0);
  await second.getByLabel("Name").fill(`${family} Tres`);
  await second.getByRole("button", { name: "Save" }).click();
  await expect(second).toContainText("Someone else changed this customer.");
  await expect(second.getByLabel("Name")).toHaveValue(`${family} Tres`);
  // What came back is still to be saved.
  await other.keyboard.press("Escape");
  await expect(other.getByRole("alertdialog")).toBeVisible();
});
