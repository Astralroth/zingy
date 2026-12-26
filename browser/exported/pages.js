// The site as files, inside a folder of the address: nothing may go to the root of the server.
import { expect, open, test, toast, watch } from "../test.js";

const outside = (page) => {
  const urls = [];
  page.on("request", (request) => {
    const { protocol, pathname } = new URL(request.url());
    if (protocol === "http:" && !pathname.startsWith("/zingy/")) urls.push(pathname);
  });
  return urls;
};

test("its pages, styles and links are all inside", async ({ page }) => {
  const [asked, problems, missing] = [outside(page), watch(page), []];
  page.on("response", (response) => response.status() >= 400 && missing.push(response.url()));
  await open(page, "/zingy/");
  await page.getByRole("main").getByRole("link", { name: /^See all/ }).first().click();
  await expect(page).toHaveURL(/\/zingy\/components$/);
  const links = await page.locator("a[href^='/']").evaluateAll((all) => [...new Set(all.map((a) => a.getAttribute("href").split("#")[0]))]);
  expect(links.length).toBeGreaterThan(100);
  expect(links.filter((link) => !link.startsWith("/zingy/"))).toEqual([]);
  for (const link of links) expect((await page.request.get(link)).status(), link).toBe(200);
  // Three deep, with pictures.
  await open(page, "/zingy/components/gallery");
  await expect(page.locator(".gallery img").first()).toHaveJSProperty("complete", true);
  expect(await page.locator(".gallery img").first().evaluate((img) => img.naturalWidth)).toBeGreaterThan(0);
  expect([asked, problems, missing]).toEqual([[], [], []]);
});

test("the examples go on answering", async ({ page }) => {
  const asked = outside(page);
  await open(page, "/zingy/components/hx-form");
  const form = page.locator(".example").first();
  await form.getByRole("textbox", { name: "Name" }).fill("Ana <b>");
  await form.getByRole("textbox", { name: "Message" }).fill("Hello");
  await form.getByRole("button", { name: "Send" }).click();
  await expect(toast(page, "Thank you, Ana <b>.")).toBeVisible();
  await open(page, "/zingy/components/calendar");
  await page.locator(".example").first().getByRole("link", { name: "Next" }).click();
  await expect(page.locator(".example").first().getByRole("heading")).toHaveText(/January 2027/);
  await open(page, "/zingy/components/modal");
  await page.locator(".example").first().getByRole("button", { name: "Open", exact: true }).click();
  await expect(page.getByRole("dialog")).toBeVisible();
  expect(asked).toEqual([]);
});

test("the search finds a page and goes to it", async ({ page }) => {
  await open(page, "/zingy/docs");
  await page.keyboard.press("Control+k");
  await page.getByRole("dialog").getByRole("combobox").pressSequentially("sortable");
  await page.getByRole("option", { name: "SortableList", exact: true }).click();
  await expect(page).toHaveURL(/\/zingy\/components\/sortable-list$/);
});

test("a list and its detail go back and are reloaded", async ({ page }) => {
  await open(page, "/zingy/orders");
  await page.getByRole("link", { name: /Order 7/ }).click();
  await expect(page).toHaveURL(/\/zingy\/orders\/7$/);
  await page.getByRole("link", { name: /Order 8/ }).click();
  await expect(page).toHaveURL(/\/zingy\/orders\/8$/);
  await page.goBack();
  await expect(page).toHaveURL(/\/zingy\/orders\/7$/);
  await expect(page.locator(".split-detail")).toContainText("7");
  await page.reload();
  await expect(page.locator(".split-detail")).toContainText("7");
});

test("an address that isn't there says so, with a way out", async ({ page }) => {
  const answer = await page.goto("/zingy/components/nothing-like-this");
  expect(answer.status()).toBe(404);
  await page.getByRole("main").getByRole("link").first().click();
  await expect(page).toHaveURL(/\/zingy\/components$/);
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
});
