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
// Only Chromium can be asked for it.
export const canListen = (page) => page.context().browser().browserType().name() === "chromium";
export const spokenIn = async (page) => {
  const client = await page.context().newCDPSession(page);
  const { nodes } = await client.send("Accessibility.getFullAXTree");
  await client.detach();
  return nodes.filter((node) => !node.ignored).map(({ role, name }) => ({ role: role?.value, name: name?.value ?? "" }));
};

// Where two pictures differ, for whoever can't see them.
const difference = (page, pictures) =>
  page.evaluate(async (pictures) => {
    const [a, b] = await Promise.all(pictures.map(async (text) => {
      const image = await createImageBitmap(new Blob([Uint8Array.from(atob(text), (c) => c.charCodeAt(0))]));
      const paper = new OffscreenCanvas(image.width, image.height).getContext("2d");
      paper.drawImage(image, 0, 0);
      return paper.getImageData(0, 0, image.width, image.height);
    }));
    const sizes = `${a.width}x${a.height} and ${b.width}x${b.height}`;
    if (a.width !== b.width || a.height !== b.height) return sizes;
    let [left, top, right, bottom, count] = [a.width, a.height, 0, 0, 0];
    for (let i = 0; i < a.data.length; i += 4) {
      if (a.data[i] === b.data[i] && a.data[i + 1] === b.data[i + 1] && a.data[i + 2] === b.data[i + 2]) continue;
      const [x, y] = [(i / 4) % a.width, Math.floor(i / 4 / a.width)];
      [left, top, right, bottom] = [Math.min(left, x), Math.min(top, y), Math.max(right, x), Math.max(bottom, y)];
      count++;
    }
    return `${sizes}: ${count} pixels, from ${left},${top} to ${right},${bottom}`;
  }, pictures.map((picture) => picture.toString("base64")));

// If a part of the page looks different after changing something in it.
export const looksDifferent = async (part, change) => {
  const shot = () => part.screenshot({ animations: "disabled", caret: "hide" });
  // With some typefaces, Chromium measures the code again after the first picture.
  await shot();
  const before = await shot();
  const again = await shot();
  if (!again.equals(before)) {
    const page = part.page();
    throw new Error(`without a change, ${page.url()} doesn't look the same. ${await difference(page, [before, again])}`);
  }
  await part.evaluate(change);
  return !(await shot()).equals(before);
};
