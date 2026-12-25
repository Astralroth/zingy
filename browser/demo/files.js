import { arrived, expect, open, test, toast } from "../test.js";

const MB = 1024 * 1024;
const file = (name, size = 1000) => ({ name, mimeType: "application/octet-stream", buffer: Buffer.alloc(size, "a") });

test.beforeEach(async ({ page }) => {
  await open(page, "/requests");
  await page.getByRole("button", { name: "New request" }).click();
  const dialog = page.getByRole("dialog", { name: "New request" });
  await dialog.getByLabel("What do you need?").fill("With files");
  await dialog.getByLabel("Details").fill("To try them.");
  await arrived(page);
  await dialog.getByRole("button", { name: "Send" }).click();
  await expect(dialog).toHaveCount(0);
  await arrived(page);
  await page.getByRole("link", { name: "With files" }).first().click();
  await expect(page.getByRole("heading", { level: 1 })).toContainText("With files");
  await open(page, page.url());
});

const parts = (page) => {
  const field = page.getByLabel(/^Add a file/);
  const form = page.locator("form").filter({ has: field });
  return { field, form, attach: form.getByRole("button", { name: "Attach" }), bar: form.locator(".upload") };
};
const attached = (page, name) => page.locator(".file-list").getByRole("link", { name, exact: true });

test("a file is sent, with how much is left, and more can follow", async ({ page }) => {
  const { field, form, attach, bar } = parts(page);
  // What the bar goes through, since on this computer it takes an instant.
  await page.evaluate(() => {
    window.seen = [];
    addEventListener("htmx:xhr:progress", ({ target }) => {
      const bar = target.querySelector(".upload");
      seen.push({ hidden: bar.hidden, value: bar.getAttribute("value") });
    });
  });
  await expect(bar).toBeHidden();
  await field.setInputFiles(file("large.bin", 9 * MB));
  await attach.click();
  await expect(attached(page, "large.bin")).toBeVisible();
  const seen = await page.evaluate(() => window.seen);
  expect(seen.length).toBeGreaterThan(0);
  expect(seen.every(({ hidden }) => !hidden)).toBe(true);
  // All of it is there, and the server is still busy with it.
  expect(seen.at(-1).value).toBeNull();
  // The form arrives again, empty.
  await expect(bar).toBeHidden();
  await expect(field).toHaveValue("");
  await arrived(page);
  await field.setInputFiles(file("small.txt"));
  await form.getByRole("button", { name: "Attach" }).click();
  await expect(attached(page, "small.txt")).toBeVisible();
  await expect(attached(page, "large.bin")).toBeVisible();
});

test("one that is too large isn't sent", async ({ page }) => {
  const { field } = parts(page);
  let sent = 0;
  page.on("request", (request) => (sent += request.method() === "POST"));
  await field.setInputFiles(file("huge.bin", 10 * MB + 1));
  await expect(toast(page, "Files can be up to 10 MB.")).toBeVisible();
  await expect(field).toHaveValue("");
  expect(sent).toBe(0);
});

test("without a file, it says so", async ({ page }) => {
  const { form, attach } = parts(page);
  await attach.click();
  await expect(form.getByText("Choose a file.")).toBeVisible();
  await expect(form.locator("[type=file]")).toHaveAttribute("aria-invalid", "true");
});

test("one that is dropped is chosen", async ({ page, browserName }) => {
  test.skip(browserName !== "chromium", "the others don't take a file from a script");
  const { field, attach } = parts(page);
  const data = await page.evaluateHandle(() => {
    const transfer = new DataTransfer();
    transfer.items.add(new File(["hello"], "dropped.txt", { type: "text/plain" }));
    return transfer;
  });
  await field.dispatchEvent("drop", { dataTransfer: data });
  await expect(field).toHaveValue(/dropped\.txt$/);
  await attach.click();
  await expect(attached(page, "dropped.txt")).toBeVisible();
});

test.describe("when it can't be sent", () => {
  test.use({ failing: true });

  test("the file is still chosen, to try again", async ({ page }) => {
    const { field, attach, bar } = parts(page);
    await field.setInputFiles(file("again.txt"));
    await page.route("**/files", (route) => route.abort());
    await attach.click();
    await expect(page.locator("#toasts .danger")).toBeVisible();
    await expect(bar).toBeHidden();
    await expect(field).toHaveValue(/again\.txt$/);
    await expect(attach).toBeEnabled();
    await page.unroute("**/files");
    await attach.click();
    await expect(attached(page, "again.txt")).toBeVisible();
  });
});
