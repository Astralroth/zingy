import { example, expect, open, test } from "../test.js";

// The site is in English. This is what an application in Spanish says, which its own tests check.
const inSpanish = (page) =>
  page.route(/\/components\//, async (route) => {
    const response = await route.fetch();
    const body = (await response.text()).replace('<html lang="en"', '<html lang="es" data-language="es"');
    await route.fulfill({ response, body });
  });

// The browser is in English, from the United States.
test("the dates are in the language of the application", async ({ page }) => {
  await inSpanish(page);
  const times = await example(page, "local-time");
  await expect(times.getByText("Paid on")).toContainText(/22 dic 2026, 12:04/);
  await expect(times.getByText("Delivered on")).toContainText("24 dic 2026");
  const hours = await example(page, "time-range");
  await expect(hours.getByRole("group", { name: "Opening hours" }).getByRole("status")).toHaveText("9 h 30 min");
  const moment = await example(page, "date-time-field");
  await expect(moment.getByText("hora de Chile")).toBeVisible();
});

test("the time left and how long ago are in the language of the application", async ({ page }) => {
  await inSpanish(page);
  await page.clock.install({ time: "2029-12-30T20:59:00Z" });
  await expect((await example(page, "countdown")).getByRole("timer").first()).toContainText(/^\d+ d \d+ h$/);
  await page.clock.setFixedTime("2026-12-22T18:04:05Z");
  await expect((await example(page, "conversation")).locator("time").first()).toHaveText("hace 3 horas");
});

// "5,678.90" is what whoever has this browser writes.
test("the separators of an amount are the ones of the browser", async ({ page }) => {
  await inSpanish(page);
  const amount = (await example(page, "money-field")).locator("input[type=text]").first();
  // When it takes the focus, it loses its separators.
  await amount.focus();
  await amount.fill("5,678.90");
  await amount.blur();
  await expect(amount).toHaveValue("5,678.90");
  expect(await amount.evaluate((field) => field.validity.valid)).toBe(true);
});

test.describe("from Mexico", () => {
  test.use({ locale: "es-MX" });

  test("in Spanish, dates are as each country writes them", async ({ page }) => {
    await inSpanish(page);
    await open(page, "/components/local-time");
    const expected = await page.evaluate(() => new Date("2026-12-24T00:00").toLocaleDateString("es-MX", { dateStyle: "medium" }));
    await expect(page.locator(".example").first().getByText("Delivered on")).toContainText(expected);
  });
});

test.describe("from France", () => {
  test.use({ locale: "fr-FR" });

  test("without a language, the dates are the ones of whoever looks", async ({ page }) => {
    await open(page, "/components/local-time");
    await expect(page.locator(".example").first().getByText("Delivered on")).toContainText("24 déc. 2026");
  });
});
