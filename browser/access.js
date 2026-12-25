// What a machine can check of what people with disabilities need. None of it replaces trying a
// screen reader.
import AxeBuilder from "@axe-core/playwright";
import { expect } from "./test.js";

const rules = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa", "best-practice"];

// Each field that is wrong, with what is wrong said by it or by its group, and no error that
// nobody says.
const loneErrors = (page) =>
  page.evaluate(() => {
    const describe = (elt) => (elt?.getAttribute("aria-describedby") ?? "").split(" ").filter(Boolean);
    const isSeen = (elt) => elt.checkVisibility() && elt.textContent.trim();
    const errors = [...document.querySelectorAll(".error")].filter(isSeen);
    const wrong = [...document.querySelectorAll("[aria-invalid=true]")].filter((elt) => elt.checkVisibility());
    const saysIt = (elt) => {
      const ids = [...describe(elt), ...describe(elt.closest("fieldset, [role=group]"))];
      return errors.some((error) => ids.includes(error.id));
    };
    const described = new Set([...document.querySelectorAll("[aria-describedby]")].flatMap(describe));
    return [
      ...wrong.filter((elt) => !saysIt(elt)).map((elt) => `a field without its error: ${elt.outerHTML.slice(0, 200)}`),
      ...errors.filter(({ id }) => !described.has(id)).map((elt) => `an error of nobody: ${elt.outerHTML.slice(0, 200)}`),
    ];
  });

// What is wrong in the page as it is now, in few words.
export const problemsIn = async (page, where = "") => {
  // Half way through a change, the colors are neither one nor the other.
  await page.evaluate(() => Promise.allSettled(document.getAnimations()
    .filter((one) => one.effect.getComputedTiming().iterations !== Infinity).map((one) => one.finished)));
  // On a wide screen, the menu at the side is a closed `details` whose content is seen anyway. axe
  // believes that nobody can reach it, and wouldn't look inside: `keyboard.js` checks that Tab does.
  await page.evaluate(() => {
    for (const details of document.querySelectorAll(".side-nav > details")) {
      if (!details.querySelector("summary").checkVisibility()) details.open = true;
    }
  });
  const { violations } = await new AxeBuilder({ page }).withTags(rules).analyze();
  const found = violations.flatMap(({ id, nodes }) =>
    nodes.map(({ target, failureSummary }) => `${id}: ${target.join(" ")}: ${failureSummary.replace(/\s+/g, " ")}`));
  return [...found, ...(await loneErrors(page))].map((problem) => `${where} ${problem}`);
};

export const expectNoProblems = async (page) => expect(await problemsIn(page)).toEqual([]);

export const schemes = ["light", "dark"];

// Presses Tab until it goes out of the page, and returns what `look` says of each stop.
export const stopsIn = async (page, look) => {
  const found = [];
  for (let i = 0; i < 400; i++) {
    await page.keyboard.press("Tab");
    const stop = await page.evaluate(look);
    if (stop === null) return found;
    found.push(stop);
  }
  throw new Error("the keyboard never goes out of the page");
};

// What a screen reader is given, as the browser has it: without what is behind an open window.
export const spokenIn = async (page) => {
  const client = await page.context().newCDPSession(page);
  const { nodes } = await client.send("Accessibility.getFullAXTree");
  await client.detach();
  return nodes.filter((node) => !node.ignored).map(({ role, name }) => ({ role: role?.value, name: name?.value ?? "" }));
};

// If a part of the page looks different after changing something in it.
export const looksDifferent = async (part, change) => {
  const shot = () => part.screenshot({ animations: "disabled", caret: "hide" });
  const before = await shot();
  expect((await shot()).equals(before), "without a change, it looks the same").toBe(true);
  await part.evaluate(change);
  return !(await shot()).equals(before);
};
