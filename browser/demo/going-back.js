// Going back, forward and reloading: what the browser keeps by itself must agree with the page.
import { expect, open, test } from "../test.js";

test("going back shows the list as it was, and its fields agree with it", async ({ page }) => {
  await open(page, "/requests");
  const [search, priority] = [page.getByRole("searchbox", { name: "Search requests" }), page.getByRole("combobox", { name: "Priority" })];
  await priority.selectOption("high");
  await expect(page).toHaveURL(/priority=high/);
  await priority.selectOption("low");
  await expect(page).toHaveURL(/priority=low/);
  await search.fill("nothing like this");
  await expect(page).toHaveURL(/q=nothing/);
  await expect(page.getByText("There are no requests here.")).toBeVisible();
  await page.goBack();
  await expect(page).toHaveURL(/priority=low/);
  await expect(priority).toHaveValue("low");
  await expect(search).toHaveValue("");
  await page.goBack();
  await expect(page).toHaveURL(/priority=high/);
  await expect(priority).toHaveValue("high");
  await expect(page.locator(".active-filters")).toContainText("High");
  await page.goForward();
  await expect(page).toHaveURL(/priority=low/);
  await expect(priority).toHaveValue("low");
  await page.reload();
  await expect(priority).toHaveValue("low");
});

test("going back from another page leaves nothing open", async ({ page }) => {
  await open(page, "/customers");
  await page.getByRole("button", { name: "New customer" }).click();
  await page.getByRole("dialog").getByLabel("Name").fill("Half written");
  await page.goto("/requests");
  await page.goBack();
  await expect(page).toHaveURL("/customers");
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Customers");
  await expect(page.locator(":is(input, select, textarea):focus")).toHaveCount(0);
});
