// For who changes how pages look: high contrast, less movement, larger letters and more space.
import { componentPages, example, expect, isWide, open, test } from "../test.js";
import { looksDifferent, schemes } from "../access.js";

const uncheck = (part) => (part.querySelector(":checked").checked = false);
const notCurrent = (part) => part.querySelector("[aria-current]").removeAttribute("aria-current");

for (const colorScheme of schemes) {
  test.describe(`with the colors of the system, ${colorScheme}`, () => {
    // In WebKit, Playwright adds a style to take each picture, and the security policy blocks it.
    test.use({ colorScheme, contextOptions: { forcedColors: "active" }, bypassCSP: true });

    // Most backgrounds, all shadows and the colors of the application are gone. Without what says
    // it, each part must still look different.
    const states = {
      "the page of the menu": ["menu", ".topbar", notCurrent],
      "the page at the side": ["side-nav", ".example", notCurrent],
      "the tab chosen": ["tabs", ".example [role=tablist]", (part) =>
        part.querySelector("[aria-selected=true]").setAttribute("aria-selected", "false")],
      "a switch": ["checkbox", ".example", (part) => (part.querySelector("[role=switch]").checked = true)],
      "a checkbox": ["checkbox", ".example", uncheck],
      "one option of some": ["radio-group", ".example", uncheck],
      "one button of some": ["radio-group", ".example .joined", uncheck],
      "the stars": ["rating", ".example .rating", uncheck],
      // Without its name, which appears below.
      "a color": ["color-choice", ".example .swatch", uncheck],
      "a row chosen": ["table", ".example .table", (part) => (part.querySelector("[name=id]").checked = true)],
      "a vote": ["vote-buttons", ".example .votes", (part) => part.querySelector("button").setAttribute("aria-pressed", "true")],
      "what is done": ["todo-list", ".example", uncheck],
      "a cell with changes": ["editable-table", ".example .table", (part) =>
        part.querySelector("td").toggleAttribute("data-changed")],
      "where a process is": ["flow", ".example", (part) => part.querySelector(".current").classList.remove("current")],
      "the step of now": ["steps", ".example", notCurrent],
      // The calendar of the example is of another day.
      "today": ["calendar", ".example table", (part) => part.querySelector("td:not(.outside)").setAttribute("aria-current", "date")],
      "a row open": ["tree-table", ".example .table", (part) =>
        part.querySelector("[aria-expanded=true]").setAttribute("aria-expanded", "false")],
      "how much there is": ["progress", ".example", (part) => (part.querySelector("progress").value = 1)],
    };
    for (const [name, [slug, selector, change]] of Object.entries(states)) {
      test(`${name} is seen`, async ({ page }) => {
        await example(page, slug);
        expect(await looksDifferent(page.locator(selector).first(), change)).toBe(true);
      });
    }

    test("the option of the arrows is seen", async ({ page }) => {
      const part = await example(page, "autocomplete");
      await part.getByRole("combobox", { name: "Customer" }).pressSequentially("a");
      await expect(page.getByRole("option").first()).toBeVisible();
      await page.keyboard.press("ArrowDown");
      const background = (option) => option.evaluate((elt) => getComputedStyle(elt).backgroundColor);
      const chosen = await background(page.getByRole("option", { selected: true }));
      expect(chosen).not.toBe(await background(page.getByRole("option", { selected: false }).first()));
    });

    test("a notice that wasn't read has a line of its own", async ({ page }) => {
      const part = await example(page, "notification-bell");
      await part.getByRole("button", { name: "Notifications" }).click();
      const line = (notice) => notice.evaluate((li) => getComputedStyle(li).borderLeftColor);
      const [unread, read] = [part.locator(".notices .unread").first(), part.locator(".notices li:not(.unread)")];
      await expect(read).toBeVisible();
      expect(await line(unread)).not.toBe(await line(read));
    });

    test("the focus is seen", async ({ page }) => {
      const focused = [["button", "button"], ["field", "input"], ["breadcrumbs", "a"], ["radio-group", ".joined :checked"],
        ["rating", ":checked"], ["color-choice", ":checked"], ["checkbox", "[role=switch]"], ["tabs", "[role=tab]"], ["slider", "input"]];
      for (const [slug, selector] of focused) {
        const part = await example(page, slug);
        await page.keyboard.press("Tab");
        const field = part.locator(selector).first();
        // Without the cursor, which blinks: with these colors it can't be hidden.
        await field.evaluate((elt) => (elt.readOnly = true));
        await field.focus();
        // Something that the mark can't fill whole: it may be around it.
        expect(await looksDifferent(page.locator("main"), () => document.activeElement.blur()), slug).toBe(true);
      }
    });

    test("the parts of a chart are told apart", async ({ page }) => {
      const charts = [["donut", "path, circle:not(.nothing)", "stroke", 3], ["stacked-bars", "rect", "fill", 3],
        ["stacked-columns", "rect", "fill", 2], ["bars", "rect", "fill", 1], ["columns", "rect", "fill", 1],
        ["funnel", "rect", "fill", 1], ["line-chart", "polyline", "stroke", 1], ["sparkline", "polyline", "stroke", 1],
        ["treemap", "rect", "stroke", 1], ["gantt", ".done", "fill", 1], ["gauge", "path", "stroke", 2]];
      const wrong = [];
      for (const [slug, marks, paint, least] of charts) {
        const part = await example(page, slug);
        const colors = await part.locator("svg").locator(marks).evaluateAll((all, paint) =>
          [...new Set(all.map((mark) => getComputedStyle(mark)[paint]))], paint);
        const paper = await page.evaluate(() => getComputedStyle(document.body).backgroundColor);
        if (colors.filter((color) => color !== paper && color !== "none").length < least) wrong.push(`${slug}: ${colors} on ${paper}`);
      }
      expect(wrong).toEqual([]);
    });

    test("what is loading has a shape", async ({ page }) => {
      await page.route("/reports/sales", () => {});
      const part = await example(page, "lazy");
      const line = part.locator(".outline").first();
      await expect(line).toBeVisible();
      const color = (elt) => getComputedStyle(elt).backgroundColor;
      expect(await line.evaluate(color)).not.toBe(await page.locator("body").evaluate(color));
    });
  });
}

test.describe("with less movement", () => {
  test.use({ contextOptions: { reducedMotion: "reduce" } });

  test("nothing slides, blinks or goes on moving", async ({ page }) => {
    test.slow();
    const moving = [];
    for (const url of await componentPages(page)) {
      await open(page, url);
      const found = await page.evaluate(() => {
        // A slow turn is how some know that it is still busy.
        const animated = document.getAnimations().map((one) => one.effect.target).filter((elt) => !elt.matches(".spinner"));
        const all = [...document.querySelectorAll("*")].filter((elt) => {
          const style = getComputedStyle(elt);
          const change = [style, getComputedStyle(elt, "::before"), getComputedStyle(elt, "::after")]
            .some(({ transitionDuration }) => transitionDuration.split(", ").some((time) => parseFloat(time) > 0));
          return change || style.scrollBehavior === "smooth";
        });
        return [...animated, ...all].map((elt) => elt.outerHTML.slice(0, 120));
      });
      moving.push(...found.map((html) => `${url} ${html}`));
    }
    expect(moving).toEqual([]);
  });
});

// Whatever text goes out of the box that cuts it, or of its button or its cell.
const cutTexts = (page) =>
  page.evaluate(() => {
    const found = [];
    const texts = document.createTreeWalker(document.querySelector("main"), NodeFilter.SHOW_TEXT);
    while (texts.nextNode()) {
      const text = texts.currentNode;
      const parent = text.parentElement;
      if (!text.data.trim() || !parent.checkVisibility({ visibilityProperty: true })) continue;
      // Only for screen readers, or cut on purpose with a button to see the rest.
      if (parent.closest(".unseen, .if-wide, .read-more.cut, script, option")) continue;
      const range = document.createRange();
      range.selectNodeContents(text);
      const { left, right, top, bottom } = range.getBoundingClientRect();
      for (let box = parent; box && box !== document.body; box = box.parentElement) {
        const { overflowX, overflowY } = getComputedStyle(box);
        const cuts = (way) => way === "hidden" || way === "clip";
        const holds = box === parent && box.matches(".button, .badge, [role=tab], kbd");
        const at = box.getBoundingClientRect();
        const isOut = ((cuts(overflowX) || holds) && (left < at.left - 1 || right > at.right + 1)) ||
          ((cuts(overflowY) || holds) && (top < at.top - 1 || bottom > at.bottom + 1));
        if (isOut) found.push(`${box.tagName}.${box.getAttribute("class")}: ${text.data.trim().slice(0, 60)}`);
        // From here on, it is reached by moving it.
        if ([overflowX, overflowY].includes("auto")) break;
      }
    }
    return found;
  });

test.describe("in every page", () => {
  // They leave each one before what it loads arrives, and in WebKit htmx says that it failed.
  test.use({ failing: true });

  test("with more space between letters, words and lines, every text is read whole", async ({ page }) => {
    test.slow();
    const problems = [];
    for (const width of [1280, 390]) {
      await page.setViewportSize({ width, height: 844 });
      for (const url of await componentPages(page)) {
        await open(page, url);
        const before = await cutTexts(page);
        // What WCAG 1.4.12 asks for. The security policy only blocks styles written in the page.
        await page.evaluate(() => {
          const sheet = new CSSStyleSheet();
          sheet.replaceSync(`* { line-height: 1.5 !important; letter-spacing: .12em !important; word-spacing: .16em !important; }
            p { margin-bottom: 2em !important; }`);
          document.adoptedStyleSheets = [sheet];
          return new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
        });
        problems.push(...(await cutTexts(page)).filter((text) => !before.includes(text)).map((text) => `${url} at ${width}: ${text}`));
        if (await isWide(page)) problems.push(`${url} at ${width} moves sideways`);
      }
    }
    expect(problems).toEqual([]);
  });

  // At 200%, a window of 1280 has the room of one of 640. At 400%, of 320.
  test("larger, no page moves sideways nor cuts a text", async ({ page }) => {
    test.slow();
    const problems = [];
    for (const width of [640, 320]) {
      await page.setViewportSize({ width, height: 512 });
      for (const url of ["/", "/docs", ...(await componentPages(page))]) {
        await open(page, url);
        if (await isWide(page)) problems.push(`${url} at ${width} moves sideways`);
        problems.push(...(await cutTexts(page)).map((text) => `${url} at ${width}: ${text}`));
      }
    }
    expect(problems).toEqual([]);
  });
});

test("whoever asks the browser for larger letters gets them", async ({ page }) => {
  await open(page, "/");
  const size = () => page.evaluate(() => parseFloat(getComputedStyle(document.body).fontSize));
  const before = await size();
  // The same as in the settings of the browser.
  await page.evaluate(() => (document.documentElement.style.fontSize = "200%"));
  expect(await size()).toBe(before * 2);
});
