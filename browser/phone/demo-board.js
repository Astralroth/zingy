// The board of the demo, whose cards are moved with a menu, and its windows.
import { randomUUID } from "node:crypto";
import { arrived, expect, isWide, middle, open, scrolled, test, toast } from "../phone.js";

const addRequest = async (page, title) => {
  await open(page, "/requests");
  await page.getByRole("button", { name: "New request" }).tap();
  const dialog = page.getByRole("dialog", { name: "New request" });
  await dialog.getByLabel("What do you need?").fill(title);
  await dialog.getByLabel("Details").fill("To move it.");
  await dialog.getByLabel("Needed by").fill("2099-12-31");
  await arrived(page);
  await dialog.getByRole("button", { name: "Send" }).tap();
  await expect(page.getByRole("heading", { level: 1 })).toContainText(title);
};

test("a card goes to another column with a finger", async ({ page, finger }) => {
  const title = `Board ${randomUUID().slice(0, 6)}`;
  await addRequest(page, title);
  await open(page, "/requests/board");
  expect(await isWide(page)).toBe(false);
  const column = (name) => page.locator(".board section").filter({ has: page.getByRole("heading", { name }) });
  const card = (name) => column(name).getByRole("listitem").filter({ has: page.getByRole("link", { name: title }) });
  await expect(card("Open")).toHaveCount(1);
  // From a card, a finger scrolls the page.
  const { x, y } = await middle(card("Open").getByRole("link"));
  await finger.swipe({ x, y }, { x, y: y - 250 });
  expect(await scrolled(page)).toBeGreaterThan(30);
  await card("Open").getByRole("button", { name: /^Move/ }).tap();
  await card("Open").getByRole("button", { name: "In progress" }).tap();
  await expect(toast(page, "is now in “In progress”.")).toBeVisible();
  await expect(card("In progress")).toHaveCount(1);
  await expect(card("Open")).toHaveCount(0);
});

test("a window with changes asks before it closes, also with a finger", async ({ page }) => {
  await open(page, "/requests");
  await page.getByRole("button", { name: "New request" }).tap();
  const dialog = page.getByRole("dialog", { name: "New request" });
  await dialog.getByLabel("What do you need?").fill("Half written");
  await dialog.getByRole("button", { name: "Close" }).tap();
  const question = page.getByRole("alertdialog");
  await question.getByRole("button", { name: "Cancel" }).tap();
  await expect(dialog.getByLabel("What do you need?")).toHaveValue("Half written");
  await dialog.getByRole("button", { name: "Close" }).tap();
  await question.getByRole("button", { name: "Close without saving" }).tap();
  await expect(dialog).toHaveCount(0);
});
