// What is dragged or drawn with a finger, and that the rest of the page can still be scrolled.
import { example, expect, middle, scrolled, sent, test } from "../phone.js";

test.describe("signing", () => {
  const at = async (pad, x, y) => {
    const box = await pad.boundingBox();
    return { x: box.x + x, y: box.y + y };
  };
  // How many points of the pad have ink. Read from a copy, or the browser complains.
  const ink = (pad) =>
    pad.evaluate((canvas) => {
      const copy = new OffscreenCanvas(canvas.width, canvas.height).getContext("2d");
      copy.drawImage(canvas, 0, 0);
      const { data } = copy.getImageData(0, 0, canvas.width, canvas.height);
      let count = 0;
      for (let i = 0; i < data.length; i += 4) if (data[i] < 128) count++;
      return count;
    });

  test("a finger draws, and the page stays where it is", async ({ page, finger }) => {
    const part = await example(page, "signature-field");
    const pad = part.getByRole("img");
    await pad.evaluate((canvas) => canvas.scrollIntoView({ block: "center" }));
    const before = await scrolled(page);
    await finger.swipe(await at(pad, 40, 90), await at(pad, 60, 10));
    expect(await scrolled(page)).toBe(before);
    const first = await ink(pad);
    expect(first).toBeGreaterThan(100);
    expect(await sent(part, "signature")).toEqual([expect.stringMatching(/^data:image\/png;base64,/)]);
    // Another stroke is added to the one before.
    await finger.swipe(await at(pad, 100, 20), await at(pad, 200, 80));
    expect(await ink(pad)).toBeGreaterThan(first);
    await part.getByRole("button", { name: "Clear" }).tap();
    await expect.poll(() => ink(pad)).toBe(0);
    expect(await sent(part, "signature")).toEqual([""]);
  });

  test("the palm of the hand draws nothing", async ({ page, finger }) => {
    const part = await example(page, "signature-field");
    const pad = part.getByRole("img");
    await finger.down(await at(pad, 40, 40));
    await finger.move(await at(pad, 80, 40));
    await finger.up();
    const alone = await ink(pad);
    await part.getByRole("button", { name: "Clear" }).tap();
    await expect.poll(() => ink(pad)).toBe(0);
    await finger.down(await at(pad, 40, 40), await at(pad, 200, 90));
    await finger.move(await at(pad, 80, 40));
    await finger.up();
    expect(Math.abs((await ink(pad)) - alone)).toBeLessThan(alone / 4);
  });

  test("the page is scrolled from outside of it", async ({ page, finger }) => {
    const part = await example(page, "signature-field");
    const { x, y } = await middle(part.getByText("Or type your full name"));
    await finger.swipe({ x, y }, { x, y: y - 300 });
    await expect.poll(() => scrolled(page)).toBeGreaterThan(100);
    expect(await sent(part, "signature")).toEqual([""]);
  });

  test("stays after turning the phone", async ({ page, finger }) => {
    const part = await example(page, "signature-field");
    const pad = part.getByRole("img");
    await finger.swipe(await at(pad, 40, 40), await at(pad, 90, 80));
    const [before, first] = [await sent(part, "signature"), await ink(pad)];
    await page.setViewportSize({ width: 839, height: 412 });
    expect(await sent(part, "signature")).toEqual(before);
    await pad.scrollIntoViewIfNeeded();
    // Under the finger, although the pad has another size now.
    await finger.swipe(await at(pad, 300, 20), await at(pad, 340, 20));
    expect(await ink(pad)).toBeGreaterThan(first);
    const red = await pad.evaluate((canvas) => {
      const scale = canvas.width / canvas.getBoundingClientRect().width;
      const copy = new OffscreenCanvas(1, 1).getContext("2d");
      copy.drawImage(canvas, -320 * scale, -20 * scale);
      return copy.getImageData(0, 0, 1, 1).data[0];
    });
    expect(red).toBeLessThan(128);
  });
});

test.describe("a list in order", () => {
  const order = (part) => sent(part, "step");

  test("a finger on the handle moves it, and not the page", async ({ page, finger }) => {
    const part = await example(page, "sortable-list");
    const items = part.getByRole("listitem");
    const last = await middle(items.last());
    const before = await scrolled(page);
    await finger.down(await middle(items.first().locator(".handle")));
    await finger.move({ x: last.x, y: last.y + 10 });
    await expect(items.last()).toHaveClass(/dragging/);
    await finger.up();
    expect(await scrolled(page)).toBe(before);
    expect(await order(part)).toEqual(["2", "3", "1"]);
    await expect(part.getByRole("status")).toContainText("Ask for prices");
    await expect(part.locator(".dragging")).toHaveCount(0);
  });

  test("from its text, the finger scrolls the page", async ({ page, finger }) => {
    const part = await example(page, "sortable-list");
    const name = await middle(part.getByText("Order it"));
    await finger.swipe(name, { x: name.x, y: name.y - 200 });
    await expect.poll(() => scrolled(page)).toBeGreaterThan(50);
    expect(await order(part)).toEqual(["1", "2", "3"]);
  });

  test("goes back if the phone takes the finger away", async ({ page, finger }) => {
    const part = await example(page, "sortable-list");
    await finger.down(await middle(part.locator(".handle").first()));
    await finger.move(await middle(part.getByRole("listitem").last()));
    await finger.cancel();
    expect(await order(part)).toEqual(["1", "2", "3"]);
    await expect(part.locator(".dragging")).toHaveCount(0);
  });

  test("a second finger changes nothing", async ({ page, finger }) => {
    const part = await example(page, "sortable-list");
    const [first, , third] = await part.locator(".handle").all();
    const to = await middle(part.getByRole("listitem").nth(1));
    await finger.down(await middle(first), await middle(third));
    await finger.move({ x: to.x, y: to.y + 10 });
    await finger.up();
    expect(await order(part)).toEqual(["2", "1", "3"]);
  });

  test("a list longer than the screen follows the finger", async ({ page, finger }) => {
    const part = await example(page, "sortable-list");
    // As if it had many more.
    await part.locator("ol").evaluate((list) => {
      for (let i = 4; i <= 30; i++) {
        const item = list.children[0].cloneNode(true);
        item.querySelector("[name=step]").value = i;
        list.append(item);
      }
    });
    await finger.down(await middle(part.locator(".handle").first()));
    // At the edge the finger hardly moves, as when holding it there.
    const { height } = page.viewportSize();
    await finger.move({ x: 100, y: height - 10 }, 20);
    for (let i = 0; i < 25; i++) await finger.move({ x: 100, y: height - 10 - (i % 2) }, 2);
    await finger.up();
    expect(await scrolled(page)).toBeGreaterThan(300);
    const at = (await order(part)).indexOf("1");
    expect(at).toBeGreaterThan(12);
  });
});

test("the divider of two pictures follows the finger sideways", async ({ page, finger }) => {
  const part = await example(page, "before-after");
  const slider = part.getByRole("slider");
  const { x, y } = await middle(slider);
  await finger.swipe({ x, y }, { x: x - 100, y });
  expect(Number(await slider.inputValue())).toBeLessThan(40);
  // Up and down, it is the page.
  await finger.swipe({ x, y }, { x, y: y - 200 });
  await expect.poll(() => scrolled(page)).toBeGreaterThan(50);
});

test("slides turn with a finger", async ({ page, finger }) => {
  const part = await example(page, "carousel");
  const [slides, position] = [part.locator(".slides"), part.locator(".row p")];
  const { x, y } = await middle(slides);
  await expect(position).toHaveText(/1.*2/);
  await finger.swipe({ x: x + 100, y }, { x: x - 120, y });
  await expect(position).toHaveText(/2.*2/);
  await expect(part.getByRole("button", { name: "Next" })).toHaveAttribute("aria-disabled", "true");
  await finger.swipe({ x: x - 100, y }, { x: x + 120, y });
  await expect(position).toHaveText(/1.*2/);
  // Up and down, it is the page.
  await finger.swipe({ x, y }, { x, y: y - 200 });
  await expect.poll(() => scrolled(page)).toBeGreaterThan(50);
  await expect(position).toHaveText(/1.*2/);
});

test("a wide table moves sideways without moving the page", async ({ page, finger }) => {
  const part = await example(page, "editable-table");
  const table = part.locator(".table");
  await table.evaluate((elt) => (elt.style.width = "9rem"));
  const { x, y } = await middle(part.getByRole("rowheader").first());
  await finger.swipe({ x: x + 20, y }, { x: x - 50, y });
  await expect.poll(() => table.evaluate((elt) => elt.scrollLeft)).toBeGreaterThan(20);
  expect(await page.evaluate(() => scrollX)).toBe(0);
});
