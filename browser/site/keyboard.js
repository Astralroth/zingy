// Everything can be reached with Tab, and it is seen where the focus is.
import { componentPages, expect, open, test } from "../test.js";
import { canListen, spokenIn, stopsIn } from "../access.js";

const parts = 3;
for (let part = 0; part < parts; part++) {
  test(`the keyboard reaches everything, part ${part + 1}`, async ({ page }) => {
    test.slow();
    const problems = [];
    for (const url of (await componentPages(page)).filter((_, i) => i % parts === part)) {
      await open(page, url);
      // The one that starts by itself.
      if (await page.locator("dialog[open]").count()) await page.keyboard.press("Escape");
      const wanted = await page.locator(".example").first().evaluate((example) => {
        const all = example.querySelectorAll("a[href], button, input, select, textarea, summary, [tabindex], [contenteditable]");
        const isUsed = (elt) => elt.checkVisibility() && !elt.disabled && elt.type !== "hidden";
        // Of a group, only the chosen one is a stop: the arrows go to the others.
        const isOther = (elt) => (elt.type === "radio" && !elt.checked && example.querySelector(`[name="${elt.name}"]:checked`)) ||
          (elt.matches("[role=tab]") && elt.getAttribute("aria-selected") !== "true");
        // The arrows of the field do the same as these buttons.
        const isRepeated = (elt) => elt.matches(".number [data-step]");
        const wanted = [...all].filter((elt) => isUsed(elt) && !isOther(elt) && !isRepeated(elt) && !elt.matches("[tabindex='-1']:not(a, button, input)"));
        wanted.forEach((elt, i) => (elt.dataset.wanted = i));
        example.tabIndex = -1;
        example.focus();
        return wanted.map((elt) => elt.outerHTML.slice(0, 160));
      });
      const stops = await stopsIn(page, () => {
        const elt = document.activeElement;
        if (!elt.closest(".example")) return null;
        // Some fields are transparent, over what is drawn in their place.
        // And the button of a date to open its calendar has the outline of the browser.
        let marked = elt.matches("[type=date], [type=time], [type=datetime-local]") && !elt.matches(":focus-visible");
        for (let at = elt; at && !at.matches(".example"); at = at.parentElement) {
          const { outlineStyle, outlineWidth, opacity } = getComputedStyle(at);
          if (opacity !== "0" && outlineStyle !== "none" && parseFloat(outlineWidth) >= 2) marked = true;
        }
        return { wanted: elt.dataset.wanted, marked, html: elt.outerHTML.slice(0, 160) };
      });
      const reached = new Set(stops.map((stop) => stop.wanted));
      problems.push(...wanted.filter((_, i) => !reached.has(String(i))).map((html) => `${url} is never reached: ${html}`));
      problems.push(...stops.filter(({ marked }) => !marked).map(({ html }) => `${url} doesn't show the focus: ${html}`));
    }
    expect(problems).toEqual([]);
  });
}

test("the keyboard reaches the menu at the side, and screen readers too", async ({ page, browserName }) => {
  await open(page, "/components/menu");
  // Closed for the browser, although its content is seen.
  await expect(page.locator(".side-nav > details")).not.toHaveAttribute("open");
  await page.getByRole("main").focus();
  // In Safari, the links have a key of their own.
  const key = browserName === "webkit" ? "Alt+Tab" : "Tab";
  await page.keyboard.press(key);
  // Firefox stops first at what can be scrolled.
  if (await page.locator(".side-nav").evaluate((nav) => nav === document.activeElement)) await page.keyboard.press(key);
  await expect(page.locator(".side-nav a").first()).toBeFocused();
  if (canListen(page)) expect(await spokenIn(page)).toContainEqual({ role: "link", name: "SplitButton" });
});
