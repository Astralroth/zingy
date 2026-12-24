import { expect, open, test, toast } from "../test.js";

// Other tests may be changing this list at the same time: each one looks for its own.
const search = async (page, text) => {
  await open(page, "/customers");
  const answer = page.waitForResponse((response) => new URL(response.url()).searchParams.get("q") === text);
  await page.getByRole("searchbox").fill(text);
  await answer;
};
const row = (page, name) => page.getByRole("row").filter({ hasText: name });
const add = async (page, name) => {
  await page.getByRole("button", { name: "New customer" }).click();
  const dialog = page.getByRole("dialog", { name: "New customer" });
  await dialog.getByLabel("Name").fill(name);
  await dialog.getByLabel("Email").fill("test@example.com");
  await dialog.getByRole("button", { name: "Save" }).click();
  await expect(dialog).toHaveCount(0);
};

test("a customer is added, with its errors first, changed and deleted", async ({ page }) => {
  await search(page, "Zacarías");
  await expect(page.getByText("No customers match your search.")).toBeVisible();
  const button = page.getByRole("button", { name: "New customer" });
  await button.click();
  const dialog = page.getByRole("dialog", { name: "New customer" });
  const [name, email] = ["Name", "Email"].map((label) => dialog.getByLabel(label));
  await expect(name).toBeFocused();
  await name.fill("Zacarías Uno");
  // The browser takes it for an email, and the server doesn't.
  await email.fill("someone@example");
  await dialog.getByRole("button", { name: "Save" }).click();
  await expect(email).toHaveAttribute("aria-invalid", "true");
  await expect(email).toBeFocused();
  await expect(name).toHaveValue("Zacarías Uno");
  await email.fill("uno@example.com");
  await page.keyboard.press("Enter");
  await expect(dialog).toHaveCount(0);
  await expect(toast(page, "Zacarías Uno was added.")).toBeVisible();
  // The list has reloaded with the same search.
  await expect(row(page, "Zacarías Uno")).toBeVisible();

  await page.getByRole("button", { name: "Edit Zacarías Uno" }).click();
  const edit = page.getByRole("dialog", { name: "Edit customer" });
  await edit.getByLabel("Name").fill("Zacarías Dos");
  await edit.getByRole("button", { name: "Save" }).click();
  await expect(row(page, "Zacarías Dos")).toBeVisible();
  await expect(row(page, "Zacarías Uno")).toHaveCount(0);

  await page.getByRole("button", { name: "Delete Zacarías Dos" }).click();
  await page.getByRole("alertdialog", { name: "Delete Zacarías Dos?" }).getByRole("button", { name: "Delete" }).click();
  await expect(toast(page, "Zacarías Dos was deleted.")).toBeVisible();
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
    const found = await names();
    expect(found.length).toBeGreaterThan(2);
    expect(found).toEqual([...found].sort((a, b) => (a < b ? -sign : sign)));
  }
  await expect(page.getByRole("searchbox")).toHaveValue("customer1");
});

test("several are deleted at once", async ({ page }) => {
  await search(page, "Yolanda");
  for (const name of ["Yolanda Uno", "Yolanda Dos", "Yolanda Tres"]) await add(page, name);
  await expect(row(page, "Yolanda")).toHaveCount(3);
  await page.getByRole("checkbox", { name: "Select Yolanda Uno" }).check();
  await page.getByRole("checkbox", { name: "Select Yolanda Dos" }).check();
  await page.locator(".selection").getByRole("button", { name: "Delete" }).click();
  const question = page.getByRole("alertdialog", { name: "Delete the customers you chose (2)?" });
  await question.getByRole("button", { name: "Delete" }).click();
  await expect(toast(page, "2 customers were deleted.")).toBeVisible();
  await expect(row(page, "Yolanda")).toHaveCount(1);
  await expect(page.locator(".selection")).toBeHidden();
});

test("what someone changes arrives in the page of another, but not while they type", async ({ page, context }) => {
  await search(page, "Ximena");
  const other = await context.newPage();
  await search(other, "Ximena");
  await add(page, "Ximena Uno");
  await expect(row(other, "Ximena Uno")).toBeVisible();

  // With a window open, the list below waits.
  await other.getByRole("button", { name: "Edit Ximena Uno" }).click();
  const dialog = other.getByRole("dialog", { name: "Edit customer" });
  await dialog.getByLabel("Name").fill("Ximena Mía");
  const told = other.evaluate(
    () => new Promise((done) => {
      // The page has already heard of it, and has had time to reload.
      const source = new EventSource(document.querySelector("meta[name=zingy-live]").content);
      let times = 0;
      source.onmessage = () => ++times === 2 && (source.close(), setTimeout(done, 1500));
    }),
  );
  await add(page, "Ximena Dos");
  await expect(row(page, "Ximena Dos")).toBeVisible();
  await told;
  await expect(row(other, "Ximena Dos")).toHaveCount(0);
  await expect(dialog.getByLabel("Name")).toHaveValue("Ximena Mía");
  await dialog.getByRole("button", { name: "Save" }).click();
  await expect(row(other, "Ximena Dos")).toBeVisible();
  await expect(row(page, "Ximena Mía")).toBeVisible();
});

test("two people change the same one, and the second is told", async ({ page, context }) => {
  await search(page, "Wanda");
  await add(page, "Wanda Uno");
  const other = await context.newPage();
  await search(other, "Wanda");
  for (const one of [page, other]) await one.getByRole("button", { name: "Edit Wanda Uno" }).click();
  const [first, second] = [page, other].map((one) => one.getByRole("dialog", { name: "Edit customer" }));
  await expect(second).toBeVisible();
  await first.getByLabel("Name").fill("Wanda Dos");
  await first.getByRole("button", { name: "Save" }).click();
  await expect(first).toHaveCount(0);
  await second.getByLabel("Name").fill("Wanda Tres");
  await second.getByRole("button", { name: "Save" }).click();
  await expect(second).toContainText("Someone else changed this customer.");
  await expect(second.getByLabel("Name")).toHaveValue("Wanda Tres");
  // What came back is still to be saved.
  await other.keyboard.press("Escape");
  await expect(other.getByRole("alertdialog")).toBeVisible();
});
