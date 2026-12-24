import { example, expect, open, test } from "../test.js";

test("tabs change with the arrows", async ({ page }) => {
  const part = await example(page, "tabs");
  const [first, second] = ["Summary", "History"].map((name) => part.getByRole("tab", { name }));
  await first.focus();
  await page.keyboard.press("ArrowRight");
  await expect(second).toBeFocused();
  await expect(second).toHaveAttribute("aria-selected", "true");
  await expect(first).toHaveAttribute("tabindex", "-1");
  await expect(part.getByRole("tabpanel", { name: "History" })).toBeVisible();
  await expect(part.getByRole("tabpanel", { name: "Summary" })).toBeHidden();
  // After the last one comes the first.
  await page.keyboard.press("ArrowRight");
  await expect(first).toBeFocused();
  await second.click();
  await expect(part.getByRole("tabpanel", { name: "History" })).toBeVisible();
});

test("a list with the detail of each one", async ({ page }) => {
  const part = await example(page, "split-view");
  const order = part.getByRole("link", { name: "Order 8" });
  await order.focus();
  await page.keyboard.press("Enter");
  await expect(part.getByText("An office chair.")).toBeVisible();
  await expect(order).toHaveAttribute("aria-current", "true");
  await expect(part.locator(".split-detail")).toBeFocused();
});

test("the pictures of a gallery turn with the arrows", async ({ page }) => {
  const part = await example(page, "gallery");
  const link = part.getByRole("link", { name: "An office chair" });
  await link.click();
  const dialog = page.locator("dialog.picture");
  await expect(dialog).toHaveAccessibleName("An office chair");
  await expect(dialog).toContainText("2 of 3");
  await page.keyboard.press("ArrowRight");
  await expect(dialog.getByRole("img", { name: "A desk", exact: true })).toBeVisible();
  await page.keyboard.press("ArrowRight");
  await expect(dialog).toContainText("1 of 3");
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  await expect(link).toBeFocused();
});

test("slides move with their buttons", async ({ page }) => {
  const part = await example(page, "carousel");
  const [previous, next] = ["Previous", "Next"].map((name) => part.getByRole("button", { name }));
  await expect(previous).toHaveAttribute("aria-disabled", "true");
  await next.click();
  await expect(part.getByText("2 of 2")).toBeVisible();
  await expect(next).toHaveAttribute("aria-disabled", "true");
  await expect(part.getByText("We are open until eight.")).toBeInViewport();
  await previous.click();
  await expect(part.getByText("1 of 2")).toBeVisible();
});

test("a long text opens and closes", async ({ page }) => {
  const part = await example(page, "read-more");
  const box = part.locator(".read-more > div");
  const height = async () => (await box.boundingBox()).height;
  const cut = await height();
  await part.getByRole("button", { name: "Read more" }).click();
  expect(await height()).toBeGreaterThan(cut);
  await part.getByRole("button").click();
  expect(await height()).toBe(cut);
});

test("two pictures are compared with the keyboard", async ({ page }) => {
  const part = await example(page, "before-after");
  await part.getByRole("slider").focus();
  await page.keyboard.press("ArrowRight");
  await expect(part.locator(".before-after")).toHaveAttribute("style", /--at: ?51%/);
});

test.describe("without a connection", () => {
  test.use({ failing: true });

  test("what couldn't be loaded can be tried again", async ({ page }) => {
    await page.route("/reports/sales", (route) => route.abort());
    const part = await example(page, "lazy");
    const again = part.getByRole("button", { name: "Try again" });
    await expect(again).toBeVisible();
    await page.unroute("/reports/sales");
    await again.click();
    await expect(part.getByText("This arrived a second after the rest.")).toBeVisible();
  });
});

test("the index of a page goes to each part", async ({ page }) => {
  await open(page, "/docs/start");
  const link = page.locator(".page-index").getByRole("link", { name: "With a database" });
  await link.click();
  await expect(page).toHaveURL(/#with-a-database$/);
  await expect(page.getByRole("heading", { name: "With a database" })).toBeInViewport();
});
