// A finger on the screen. Playwright only knows how to tap, so the rest is asked of Chromium itself:
// it decides, as in a real phone, if the finger scrolls the page or if the page gets each move.
import { test as base } from "./test.js";

export * from "./test.js";

const wait = (ms) => new Promise((done) => setTimeout(done, ms));

export const test = base.extend({
  finger: async ({ page, browserName }, use, testInfo) => {
    testInfo.skip(browserName !== "chromium", "only Chromium can be asked for it");
    const session = await page.context().newCDPSession(page);
    const send = (type, points) =>
      session.send("Input.dispatchTouchEvent", { type, touchPoints: points.map(({ x, y }, id) => ({ x, y, id })) });
    let last = [];
    const finger = {
      down: (...points) => send("touchStart", (last = points)),
      // In steps, as a finger does: with a single jump there would be nothing to follow.
      move: async (to, steps = 8) => {
        const [from, ...others] = last;
        for (let i = 1; i <= steps; i++) {
          const at = (one, other) => one + ((other - one) * i) / steps;
          last = [{ x: at(from.x, to.x), y: at(from.y, to.y) }, ...others];
          await send("touchMove", last);
          await wait(16);
        }
      },
      up: () => send("touchEnd", (last = [])),
      // What the phone does when something else takes the finger, such as a call.
      cancel: () => send("touchCancel", (last = [])),
      swipe: async (from, to) => {
        await finger.down(from);
        await finger.move(to);
        await finger.up();
        // A tap right after it would only stop what is still moving, as in a real phone.
        await wait(500);
      },
    };
    await use(finger);
  },
});

// The middle of something that is in sight.
export const middle = async (part) => {
  const { x, y, width, height } = await part.boundingBox();
  return { x: x + width / 2, y: y + height / 2 };
};

export const scrolled = (page) => page.evaluate(() => Math.round(scrollY));
