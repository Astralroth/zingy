// What all the tests share.
import { test as base, expect } from "@playwright/test";

export { expect };

// What the browser complains about in a page, content blocked by the security policy included.
export const watch = (page) => {
  const problems = [];
  page.on("pageerror", (error) => problems.push(`${page.url()}: ${error}`));
  page.on("console", (message) => {
    if (!["error", "warning"].includes(message.type())) return;
    // Firefox, about what Playwright itself does.
    if (message.text().includes("debugger eval code")) return;
    // Only advice of Firefox. The tour follows what it shows while the page moves: it is for that.
    if (message.text().includes("scroll-linked positioning effect")) return;
    problems.push(`${page.url()}: ${message.text()} (${message.location().url})`);
  });
  return problems;
};

// The browser also complains about each answer such as 422, which many tests ask for.
const isAnswer = (problem) => problem.includes("Failed to load resource");
// And htmx, about what fails.
const isFailure = (problem) => /Response Status Error|htmx:(sendError|afterRequest)/.test(problem);

export const test = base.extend({
  // For the tests where a request fails on purpose: `test.use({ failing: true })`.
  failing: [false, { option: true }],
  // In every test, even if it doesn't ask for it.
  context: async ({ context, failing }, use) => {
    const problems = [];
    context.on("page", (page) => problems.push(watch(page)));
    await use(context);
    const others = problems.flat().filter((problem) => !isAnswer(problem) && !(failing && isFailure(problem)));
    expect(others, "what the browser complained about").toEqual([]);
  },
});

// Opens a page and lets the scripts prepare it: htmx says that it is ready in a timer of 0 ms, set
// before the page has loaded.
export const open = async (page, url) => {
  await page.goto(url);
  await page.evaluate(() => new Promise((done) => setTimeout(done, 1)));
};

// What has just arrived does nothing yet: htmx prepares it 20 ms later. Nobody is that fast, except
// a test, so this goes before pressing something that arrived or changed.
export const arrived = (page) => expect(page.locator(".htmx-added")).toHaveCount(0);

// Presses where something is seen. For what goes inside a closed <details> and is seen all the same:
// Playwright believes that it is hidden in WebKit.
export const pressAt = async (part) => {
  const { x, y, width, height } = await part.boundingBox();
  await part.page().mouse.click(x + width / 2, y + height / 2);
};

// The example of a component, which is the first thing in its page.
export const example = async (page, name) => {
  await open(page, `/components/${name}`);
  return page.locator(".example").first();
};

// The addresses in a page that start like that, each one once.
export const linksIn = async (page, url, start) => {
  await open(page, url);
  const links = await page.locator(`main a[href^="${start}"]`).evaluateAll((all) => all.map((a) => a.getAttribute("href")));
  return [...new Set(links.map((link) => link.split("#")[0]))];
};

// The page of each component of the site.
export const componentPages = async (page) => {
  const all = await linksIn(page, "/components", "/components/");
  expect(all).toContain("/components/menu");
  return all.filter((url) => !url.includes("/group/"));
};

// What a form would send with that name.
export const sent = (part, name) =>
  part.locator(`[name="${name}"]:not([disabled])`).evaluateAll((fields) => fields.map(({ value }) => value));

export const toast = (page, text) => page.locator("#toasts").getByText(text);

// If the page moves sideways, as it must never do.
export const isWide = (page) =>
  page.evaluate(() => document.documentElement.scrollWidth > document.documentElement.clientWidth);

// Whoever uses the demo. It only exists in memory, while the tests run.
export const person = { name: "Ana Rojas", email: "ana@example.com", password: "correct horse battery" };
