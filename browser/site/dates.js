import { example, expect, open, sent, test } from "../test.js";

test("each end of some dates limits the other", async ({ page }) => {
  const part = await example(page, "date-range");
  const [from, to] = ["From", "To"].map((name) => part.getByLabel(name, { exact: true }));
  await from.fill("2026-12-30");
  await from.blur();
  await expect(to).toHaveAttribute("min", "2026-12-30");
  await to.fill("2027-01-10");
  await to.blur();
  await expect(from).toHaveAttribute("max", "2027-01-10");
});

test("some hours say how long they are, or that they are wrong", async ({ page }) => {
  const part = await example(page, "time-range");
  const day = part.getByRole("group", { name: "Opening hours" });
  const night = part.getByRole("group", { name: "Night shift" });
  await expect(day.getByRole("status")).toHaveText("9 hr 30 min");
  await expect(night.getByRole("status")).toContainText("8 hr");
  const to = day.getByLabel("To");
  await to.fill("08:00");
  await expect(day.getByRole("status")).not.toContainText("hr");
  expect(await to.evaluate((field) => field.validity.valid)).toBe(false);
  await to.fill("09:20");
  await expect(day.getByRole("status")).toHaveText("20 min");
  expect(await to.evaluate((field) => field.validity.valid)).toBe(true);
});

// The browser is in Chile, 3 hours behind in summer and 4 in winter.
test("a moment is shown in local time and sent in UTC", async ({ page }) => {
  const part = await example(page, "date-time-field");
  const meeting = part.getByLabel("Meeting");
  await expect(meeting).toHaveValue("2026-12-28T12:00");
  await expect(part.getByText("Chile Time")).toBeVisible();
  expect(await sent(part, "meeting")).toEqual(["2026-12-28T15:00Z"]);
  await meeting.fill("2026-07-01T09:30");
  expect(await sent(part, "meeting")).toEqual(["2026-07-01T13:30Z"]);
  await meeting.fill("");
  expect(await sent(part, "meeting")).toEqual([""]);
});

test("times are the ones of whoever looks, and days don't change", async ({ page }) => {
  const part = await example(page, "local-time");
  await expect(part.getByText("Paid on")).toContainText(/Dec 22, 2026, 12:04\sPM/);
  await expect(part.getByText("Delivered on")).toContainText("Dec 24, 2026");
});

test("a countdown goes on until it is over", async ({ page }) => {
  await page.clock.install({ time: "2029-12-31T22:59:00Z" });
  await page.clock.pauseAt("2029-12-31T22:59:30Z");
  await page.goto("/components/countdown");
  await page.clock.runFor(100);
  const timer = page.locator(".example").first().getByRole("timer");
  await expect(timer).toHaveText("1 hr 00 min");
  await page.clock.runFor(31_000);
  await expect(timer).toHaveText("59 min 59 sec");
  await page.clock.fastForward(3_600_000);
  await expect(timer).toHaveText("no time");
});

test("another month arrives without leaving the page", async ({ page }) => {
  const part = await example(page, "calendar");
  await part.getByRole("link", { name: "Next" }).focus();
  await page.keyboard.press("Enter");
  await expect(part.getByRole("heading", { name: "January 2027" })).toBeVisible();
  await expect(page).toHaveURL("/components/calendar");
  // The keyboard goes on from there.
  await expect(part.locator(":focus")).toHaveCount(1);
  await open(page, "/components/calendar");
});
