import { example, expect, open, test, toast } from "../test.js";

test("a message that was closed doesn't come back", async ({ page }) => {
  const part = await example(page, "alert");
  const notice = part.getByText("The office closes on Friday.");
  await expect(notice).toBeVisible();
  await part.getByRole("button", { name: "Close" }).click();
  await expect(notice).toBeHidden();
  await open(page, page.url());
  await expect(part.getByText("Your changes were saved.")).toBeVisible();
  await expect(notice).toBeHidden();
});

test("a window keeps the focus inside, and gives it back", async ({ page }) => {
  const part = await example(page, "modal");
  const button = part.getByRole("button", { name: "Open", exact: true });
  await button.click();
  const dialog = page.getByRole("dialog", { name: "Desk lamp" });
  await expect(dialog).toBeVisible();
  for (let i = 0; i < 6; i++) {
    await page.keyboard.press("Tab");
    // After the last one, the browser goes through its own window: never through the page below.
    const inPage = await dialog.evaluate((d) => document.activeElement !== document.body && !d.contains(document.activeElement));
    expect(inPage).toBe(false);
  }
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  await expect(button).toBeFocused();
});

test("a window at the side closes with its button", async ({ page }) => {
  const part = await example(page, "modal");
  await part.getByRole("button", { name: "Open at the side" }).click();
  const dialog = page.getByRole("dialog", { name: "Desk lamp" });
  await expect(dialog).toBeVisible();
  await dialog.getByRole("button", { name: "Close" }).click();
  await expect(dialog).toHaveCount(0);
});

test("asks before doing something, and only then does it", async ({ page }) => {
  const part = await example(page, "button");
  await page.route("/items/7", (route) => route.fulfill({ status: 204 }));
  const asked = [];
  page.on("request", (request) => request.method() === "DELETE" && asked.push(request.url()));
  const remove = part.getByRole("button", { name: "Delete" });
  const question = page.getByRole("alertdialog", { name: "Delete the lamp?" });
  await remove.click();
  await expect(question).toBeVisible();
  await question.getByRole("button", { name: "Cancel" }).click();
  await expect(question).toBeHidden();
  await expect(remove).toBeFocused();
  await remove.click();
  await page.keyboard.press("Escape");
  await expect(question).toBeHidden();
  expect(asked).toEqual([]);
  await remove.click();
  const answer = page.waitForResponse("/items/7");
  await question.getByRole("button", { name: "Delete" }).click();
  await answer;
  await expect(question).toBeHidden();
  expect(asked).toHaveLength(1);
});

test("the example that asks first gets an answer", async ({ page }) => {
  const part = await example(page, "button");
  await part.getByRole("button", { name: "Delete" }).click();
  await page.getByRole("alertdialog").getByRole("button", { name: "Delete" }).click();
  await expect(toast(page, "nothing was saved")).toBeVisible();
});

test.describe("what fails", () => {
  test.use({ failing: true });

  test("is said in a message that goes away on its own", async ({ page }) => {
    await page.clock.install();
    const part = await example(page, "modal");
    const button = part.getByRole("button", { name: "Open", exact: true });
    const message = page.locator("#toasts .alert.danger");
    for (const answer of [{ status: 403 }, { status: 404 }, { status: 503 }, { status: 500 }, "abort"]) {
      await page.route("/items/7", (route) => (answer === "abort" ? route.abort() : route.fulfill(answer)));
      await button.click();
      await expect(message).toHaveCount(1);
      await expect(message).toBeVisible();
      await expect(message).not.toBeEmpty();
      await page.clock.runFor(5000);
      await expect(message).toHaveCount(0);
      await page.unroute("/items/7");
    }
  });
});

test("the bell asks for the notices when it opens", async ({ page }) => {
  const part = await example(page, "notification-bell");
  const bell = part.getByRole("button", { name: "Notifications" });
  await bell.click();
  await expect(part.getByText("Order 7 has arrived")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(part.getByText("Order 7 has arrived")).toBeHidden();
  await expect(bell).toBeFocused();
});

test("the tour goes back and forth, and starts only once by itself", async ({ page }) => {
  const part = await example(page, "tour");
  const tour = part.getByRole("dialog");
  await expect(tour).toContainText("Ctrl+K");
  await expect(tour).toContainText("1 of 2");
  await expect(tour.getByRole("button", { name: "Next" })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(tour).toContainText("2 of 2");
  await tour.getByRole("button", { name: "Back" }).click();
  await expect(tour).toContainText("1 of 2");
  await page.keyboard.press("Escape");
  await expect(tour).toBeHidden();
  // The browser says that it has closed a bit after hiding it, and then it is written down.
  await expect.poll(() => page.evaluate(() => Object.keys(localStorage).join())).toContain("zingy-tour-");
  await open(page, page.url());
  await expect(tour).toBeHidden();
  await part.getByRole("button", { name: "Take the tour" }).click();
  await expect(tour).toBeVisible();
});
