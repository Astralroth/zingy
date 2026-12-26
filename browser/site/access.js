// Every page of the site as axe sees it, in light and dark, also with what opens in it.
import { arrived, componentPages, example, expect, linksIn, open, test } from "../test.js";
import { expectNoProblems, problemsIn, schemes, spokenIn, canListen } from "../access.js";

const parts = 4;
for (const colorScheme of schemes) {
  test.describe(colorScheme, () => {
    test.use({ colorScheme });

    test("the start, the guide and the API", async ({ page }) => {
      test.slow();
      const urls = ["/", "/api", "/api/hx", ...(await linksIn(page, "/docs", "/docs"))];
      const problems = [];
      for (const url of urls) {
        await open(page, url);
        problems.push(...(await problemsIn(page, url)));
      }
      expect(problems).toEqual([]);
    });

    for (let part = 0; part < parts; part++) {
      test(`the components, part ${part + 1}`, async ({ page }) => {
        test.slow();
        const problems = [];
        for (const url of (await componentPages(page)).filter((_, i) => i % parts === part)) {
          await open(page, url);
          problems.push(...(await problemsIn(page, url)));
        }
        expect(problems).toEqual([]);
      });
    }

    // Everything that a button opens over the page, whatever the component.
    test("what opens in the examples", async ({ page }) => {
      test.slow();
      const problems = [];
      let opened = 0;
      for (const url of await componentPages(page)) {
        await open(page, url);
        const buttons = page.locator(".example [popovertarget]:visible");
        for (let i = 0; i < (await buttons.count()); i++) {
          await buttons.nth(i).click();
          await expect(page.locator(".menu:popover-open")).toBeVisible();
          await arrived(page);
          problems.push(...(await problemsIn(page, `${url}, open`)));
          await page.keyboard.press("Escape");
          opened++;
        }
        // By number: opening one of an accordion closes another.
        const titles = page.locator(".example summary:visible");
        for (let i = 0; i < (await titles.count()); i++) {
          if (await titles.nth(i).evaluate((title) => title.parentElement.open)) continue;
          await titles.nth(i).click();
          opened++;
          problems.push(...(await problemsIn(page, `${url}, details`)));
        }
      }
      expect(problems).toEqual([]);
      expect(opened).toBeGreaterThan(10);
    });

    const windows = {
      "a window": ["modal", (part) => part.getByRole("button", { name: "Open", exact: true }).click()],
      "a window at the side": ["modal", (part) => part.getByRole("button", { name: "Open at the side" }).click()],
      "a question": ["button", (part) => part.getByRole("button", { name: "Delete" }).click()],
      "the shortcuts": ["shortcuts", (part) => part.page().keyboard.press("?")],
      "a picture": ["picture-link", (part) => part.locator("[data-picture]").first().click()],
      "a gallery": ["gallery", (part) => part.locator("[data-picture]").first().click()],
      "a tour": ["tour", () => {}],
      "the search": ["button", async (part) => {
        await part.page().keyboard.press("Control+k");
        await part.page().getByRole("dialog").getByRole("combobox").pressSequentially("table");
        await expect(part.page().getByRole("option").first()).toBeVisible();
        await part.page().keyboard.press("ArrowDown");
      }],
    };
    for (const [name, [slug, start]] of Object.entries(windows)) {
      test(name, async ({ page }) => {
        const part = await example(page, slug);
        await start(part);
        await expect(page.locator("dialog[open]")).toBeVisible();
        await arrived(page);
        await expectNoProblems(page);
      });
    }

    test("options, with one chosen with the keyboard", async ({ page }) => {
      const part = await example(page, "autocomplete");
      await part.getByRole("combobox", { name: "Customer" }).pressSequentially("a");
      await expect(page.getByRole("option").first()).toBeVisible();
      await page.keyboard.press("ArrowDown");
      await expectNoProblems(page);
      await part.getByRole("combobox", { name: "Customer" }).fill("nobody at all");
      await expect(page.getByRole("option", { disabled: true })).toBeVisible();
      await expectNoProblems(page);
    });

    test("messages, errors and what is changed", async ({ page }) => {
      let part = await example(page, "hx-form");
      await part.getByRole("textbox", { name: "Name" }).fill("Ana");
      await part.getByRole("button", { name: "Send" }).click();
      await expect(part.getByText("Write something first.")).toBeVisible();
      await arrived(page);
      await expectNoProblems(page);
      await part.getByRole("textbox", { name: "Message" }).fill("Hello");
      await part.getByRole("button", { name: "Send" }).click();
      await expect(page.locator("#toasts").getByText("Thank you, Ana.")).toBeVisible();
      await expectNoProblems(page);

      part = await example(page, "inline-edit");
      await part.getByRole("button", { name: "Desk lamp" }).click();
      await page.getByRole("textbox", { name: "Change the name" }).fill("");
      await page.keyboard.press("Enter");
      await expect(part.getByText("Enter a name.")).toBeVisible();
      await arrived(page);
      await expectNoProblems(page);

      part = await example(page, "editable-table");
      await part.getByRole("textbox").first().fill("50");
      await expectNoProblems(page);

      part = await example(page, "todo-list");
      await part.getByRole("textbox").fill("x");
      await part.getByRole("button", { name: "Add" }).click();
      await arrived(page);
      await expectNoProblems(page);

      part = await example(page, "password-strength");
      await part.getByLabel("New password").fill("abc");
      await expect(part.locator("meter")).toBeVisible();
      await expectNoProblems(page);

      part = await example(page, "table");
      await part.getByRole("checkbox", { name: "Select the desk" }).check();
      await expectNoProblems(page);
    });

    test("each step of a form", async ({ page }) => {
      const part = await example(page, "wizard");
      await part.getByLabel("Name of the party").fill("New Year");
      await part.getByRole("button", { name: "Next" }).click();
      await expectNoProblems(page);
    });

    test("the menu on a phone", async ({ page }) => {
      await page.setViewportSize({ width: 390, height: 844 });
      await open(page, "/");
      await page.getByRole("banner").getByRole("button", { name: "Menu" }).click();
      await expectNoProblems(page);
    });
  });
}

test.describe("what is said", () => {
  test("the errors of a form, by each field", async ({ page }) => {
    const part = await example(page, "field");
    const stock = part.getByRole("textbox", { name: "Stock" });
    await expect(stock).toHaveAttribute("aria-invalid", "true");
    await expect(stock).toHaveAccessibleDescription("Enter a number.");
    await expect(part.getByRole("textbox", { name: "Email" })).not.toHaveAttribute("aria-invalid");
  });

  test("a message, also while a window is open", async ({ page }) => {
    const part = await example(page, "modal");
    const show = (text) => page.evaluate((text) =>
      document.body.dispatchEvent(new CustomEvent("zingy:toast", { detail: { tone: "danger", text }, bubbles: true })), text);
    // Without it, at least where each message is: at the end.
    const isSaid = async (text) => (await spokenIn(page)).some(({ name }) => name === text);
    const expectSaid = async (text, said) => canListen(page) && expect.poll(() => isSaid(text)).toBe(said);
    await show("Outside");
    await expectSaid("Outside", true);
    await part.getByRole("button", { name: "Open", exact: true }).click();
    const dialog = page.getByRole("dialog", { name: "Desk lamp" });
    await expect(dialog).toBeVisible();
    // The browser hides from screen readers everything that is behind it.
    await expectSaid("Outside", false);
    await show("Inside");
    await expectSaid("Inside", true);
    await expect(dialog.getByRole("status")).toHaveText("Inside");
    await page.keyboard.press("Escape");
    await expect(page.locator("#toasts").getByText("Inside")).toBeVisible();
  });

  test("what changes without moving the focus", async ({ page }) => {
    let part = await example(page, "faq-list");
    await part.getByRole("searchbox").fill("phones");
    await expect(part.getByRole("status")).toHaveText(/1/);

    part = await example(page, "carousel");
    await part.getByRole("button", { name: "Next" }).click();
    await expect(part.locator("[aria-live=polite], [role=status]")).toHaveText(/^2 /);

    part = await example(page, "sortable-list");
    await part.getByRole("button", { name: "Down: Ask for prices" }).click();
    await expect(part.getByRole("status")).toHaveText(/Ask for prices.*2/);

    part = await example(page, "transfer-list");
    await part.getByRole("checkbox", { name: "Luis Soto" }).check();
    await part.locator(".transfer-side:not([data-chosen]) > .button").click();
    await expect(part.getByRole("status")).toHaveText(/1/);

    part = await example(page, "table");
    await part.getByRole("checkbox", { name: "Select all" }).check();
    await expect(part.getByRole("status")).toHaveText(/Selected:\s*3/);
  });

  test("whether each thing is open, chosen or the current one", async ({ page }) => {
    let part = await example(page, "tabs");
    await expect(part.getByRole("tab", { selected: true })).toHaveText("Summary");

    part = await example(page, "tree-table");
    await part.getByRole("button", { name: "Assets", expanded: true }).click();
    await expect(part.getByRole("button", { name: "Assets", expanded: false })).toBeVisible();
    await expect(part.getByRole("rowheader", { name: "Cash" })).toBeHidden();

    part = await example(page, "side-nav");
    // Playwright believes that its links are hidden in WebKit: its <details> is closed.
    await expect(part.locator("a", { hasText: "Summary" })).toHaveAttribute("aria-current", "page");

    part = await example(page, "checkbox");
    await part.getByRole("switch", { name: "Quiet hours" }).press("Space");
    await expect(part.getByRole("switch", { name: "Quiet hours", checked: true })).toBeVisible();

    // The browser says by itself whether the menu of a button is open.
    if (!canListen(page)) return;
    part = await example(page, "menu");
    const states = async () => {
      const client = await page.context().newCDPSession(page);
      const { nodes } = await client.send("Accessibility.getFullAXTree");
      const button = nodes.find(({ role, name }) => role?.value === "button" && name?.value === "Actions");
      return button.properties.find(({ name }) => name === "expanded")?.value.value;
    };
    expect(await states()).toBe(false);
    await part.getByRole("button", { name: "Actions" }).click();
    expect(await states()).toBe(true);
  });
});

test("after closing a message, the keyboard goes on from the page", async ({ page }) => {
  const part = await example(page, "alert");
  await part.getByRole("button", { name: "Close" }).press("Enter");
  await expect(part.getByRole("button", { name: "Close" })).toBeHidden();
  await expect(page.getByRole("main")).toBeFocused();
});
