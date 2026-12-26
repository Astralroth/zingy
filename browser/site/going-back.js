// Forms that were half filled when someone reloaded, or went away and came back. Each browser keeps
// some fields and forgets others: what is seen and what would be sent must agree all the same.
import { example, expect, open, sent, test } from "../test.js";

const ways = {
  reloading: (page) => page.reload(),
  "going back": async (page) => {
    await page.goto("/docs");
    await page.goBack();
  },
};
const settle = (page) => page.evaluate(() => new Promise((done) => setTimeout(done, 50)));

for (const [way, goAway] of Object.entries(ways)) {
  test.describe(`after ${way}`, () => {
    const again = async (page) => {
      await goAway(page);
      await settle(page);
      return page.locator(".example").first();
    };

    test("a slider says its value", async ({ page }) => {
      let part = await example(page, "slider");
      await part.getByRole("slider").fill("75");
      part = await again(page);
      const slider = part.getByRole("slider");
      await expect(part.locator("output")).toHaveText(`${await slider.inputValue()}%`);
      await expect(slider).toHaveAttribute("aria-valuetext", `${await slider.inputValue()}%`);
    });

    test("a text says how long it is", async ({ page }) => {
      let part = await example(page, "text-area");
      await part.getByRole("textbox").fill("Half of a letter");
      part = await again(page);
      const text = await part.getByRole("textbox").inputValue();
      await expect(part.locator(".counter")).toHaveText(new RegExp(`^${text.length} / `));
    });

    test("an amount is the one that is sent", async ({ page }) => {
      let part = await example(page, "money-field");
      await part.getByRole("textbox").first().fill("4321");
      part = await again(page);
      const shown = await part.getByRole("textbox").first().inputValue();
      const plain = await part.locator(".money input[type=hidden]").first().inputValue();
      expect(plain.split(".")[0]).toBe(shown.split(".")[0].replace(/\D/g, ""));
    });

    test("a signature is the one that is seen", async ({ page }) => {
      let part = await example(page, "signature-field");
      const { x, y } = await part.getByRole("img").boundingBox();
      await page.mouse.move(x + 20, y + 20);
      await page.mouse.down();
      await page.mouse.move(x + 90, y + 60, { steps: 4 });
      await page.mouse.up();
      part = await again(page);
      const [value] = await sent(part, "signature");
      const drawn = await part.getByRole("img").evaluate((canvas) => canvas.toDataURL("image/png"));
      const empty = await part.getByRole("img").evaluate(({ width, height }) => {
        const canvas = Object.assign(document.createElement("canvas"), { width, height });
        const context = canvas.getContext("2d");
        context.fillStyle = "#fff";
        context.fillRect(0, 0, width, height);
        return canvas.toDataURL("image/png");
      });
      expect(drawn === empty).toBe(!value);
    });

    test("an option chosen by typing is the one that is sent", async ({ page }) => {
      let part = await example(page, "autocomplete");
      await part.getByRole("combobox").first().pressSequentially("ana");
      await part.getByRole("option").first().click();
      part = await again(page);
      const [value] = await sent(part, "customer");
      expect(Boolean(await part.getByRole("combobox").first().inputValue())).toBe(Boolean(value));
    });

    test("two lists send what is in the second", async ({ page }) => {
      let part = await example(page, "transfer-list");
      const [available, chosen] = ["Available", "Chosen"].map((name) => part.getByRole("group", { name }));
      await available.getByRole("checkbox").first().check();
      await available.getByRole("button", { name: "Choose" }).click();
      part = await again(page);
      const count = await chosen.getByRole("listitem").count();
      expect(await sent(part, "member")).toHaveLength(count);
      await expect(available.getByRole("checkbox", { checked: true })).toHaveCount(0);
      await expect(available.getByRole("button", { name: "Choose" })).toBeDisabled();
    });

    test("the bar of a table counts the rows that are chosen", async ({ page }) => {
      let part = await example(page, "table");
      await part.locator(".choice [name]").first().check();
      await expect(part.locator(".selection")).toBeVisible();
      part = await again(page);
      const count = await part.locator(".choice [name]:checked").count();
      await expect(part.locator(".selection")).toBeVisible({ visible: count > 0 });
    });

    test("a password is hidden again", async ({ page }) => {
      let part = await example(page, "field");
      await part.locator("input[type=password]").fill("secret");
      await part.getByRole("button", { name: "Show" }).click();
      part = await again(page);
      await expect(part.locator("input[type=password]")).toHaveCount(1);
      await expect(part.getByRole("button", { name: "Show" })).toBeVisible();
    });

    test("neither day of a range goes past the other", async ({ page }) => {
      let part = await example(page, "date-range");
      await part.locator("[name=to]").fill("2027-03-01");
      await part.locator("[name=from]").fill("2027-02-01");
      part = await again(page);
      const [from, to] = [part.locator("[name=from]"), part.locator("[name=to]")];
      await expect(from).toHaveAttribute("max", await to.inputValue());
      await expect(to).toHaveAttribute("min", await from.inputValue());
    });

    test("the hours of a range say how long they are", async ({ page }) => {
      let part = await example(page, "time-range");
      await part.locator("input[name=closes]").fill("10:00");
      part = await again(page);
      const closes = await part.locator("input[name=closes]").inputValue();
      await expect(part.getByRole("status").first()).toHaveText(closes === "10:00" ? "1 hr" : "9 hr 30 min");
    });
  });
}

test("the list and the detail of an address go back together", async ({ page }) => {
  await open(page, "/orders");
  await page.getByRole("link", { name: /Order 7/ }).click();
  await expect(page).toHaveURL("/orders/7");
  await page.getByRole("link", { name: /Order 8/ }).click();
  await expect(page).toHaveURL("/orders/8");
  await page.goBack();
  await expect(page).toHaveURL("/orders/7");
  await expect(page.locator(".split-view nav [aria-current]")).toContainText("7");
  await expect(page.locator(".split-detail")).toContainText("7");
});
