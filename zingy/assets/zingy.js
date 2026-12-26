// The only things the server can't do on its own: modals, menus, confirmations,
// toasts, tabs, theme, autocomplete, copying, seeing passwords, editing in place, numbers, quick search, local times and retrying what didn't load.
(() => {
  // Screen readers can't reach what is outside of an open window, so it says the message too. They
  // only read what changes in something that was already there.
  const sayInside = (text) => {
    const dialog = [...document.querySelectorAll("dialog:modal")].at(-1);
    if (!dialog) return;
    let status = dialog.querySelector(":scope > .toast-said");
    if (!status) {
      status = document.createElement("p");
      status.className = "unseen toast-said";
      status.setAttribute("role", "status");
      dialog.append(status);
    }
    status.textContent = "";
    setTimeout(() => (status.textContent = text), 100);
    setTimeout(() => status.textContent === text && (status.textContent = ""), 5000);
  };

  const showToast = (tone, text) => {
    const toast = document.createElement("div");
    toast.className = `alert ${tone}`;
    toast.textContent = text;
    const toasts = document.getElementById("toasts");
    toasts.append(toast);
    // Reopening it places it above any open modal.
    toasts.hidePopover();
    toasts.showPopover();
    setTimeout(() => toast.remove(), 5000);
    sayInside(text);
  };

  const selectTab = (tab) => {
    for (const other of tab.parentElement.children) {
      const active = other === tab;
      other.setAttribute("aria-selected", active);
      other.tabIndex = active ? 0 : -1;
      document.getElementById(other.getAttribute("aria-controls")).hidden = !active;
    }
  };

  // Asks in its own window, instead of in one of the browser.
  const ask = (question, button, tone, accepted) => {
    const dialog = document.getElementById("confirm");
    const accept = dialog.querySelector("[value=ok]");
    dialog.querySelector("p").textContent = question;
    accept.textContent = button;
    accept.className = `button ${tone}`;
    dialog.returnValue = "";
    dialog.onclose = () => {
      if (dialog.returnValue === "ok") accepted();
    };
    dialog.showModal();
  };

  // Compared with what the server sent.
  const isFieldChanged = (field) =>
    field.matches("select") ? field.value !== (field.querySelector("[selected]") ?? field.options[0])?.value
      : field.matches("[type=checkbox], [type=radio]") ? field.checked !== field.defaultChecked
        : field.value !== field.defaultValue;
  const isChanged = (part) => "changed" in part.dataset || part.querySelector("form[method=post] :is(.chosen, .repeated, .sortable, .transfer, .signature)[data-changed]") ||
    [...part.querySelectorAll("form[method=post] :is(input, textarea, select)")].some(isFieldChanged);
  const closeModal = (dialog) => {
    if (!isChanged(dialog)) return dialog.close();
    const { discard, discardButton } = document.getElementById("confirm").dataset;
    ask(discard, discardButton, "danger", () => dialog.close());
  };

  // The browser gives the focus back to what had it, but one that comes back with errors is another
  // window, which only knows of the one it replaces.
  let opener;
  document.addEventListener("htmx:beforeSwap", ({ detail: { target } }) => {
    if (target.id === "modal" && !target.querySelector("dialog[open]")) opener = document.activeElement;
  });
  const giveFocusBack = () => {
    if (document.activeElement !== document.body || document.querySelector("dialog[open]")) return;
    // Its list may have been replaced meanwhile.
    (opener?.isConnected ? opener : opener?.id && document.getElementById(opener.id))?.focus();
  };

  document.addEventListener("htmx:afterSwap", (e) => {
    if (e.detail.target.id !== "modal") return;
    const dialog = e.detail.target.querySelector("dialog");
    if (!dialog) return;
    // It came back with errors: what it has is still to be saved.
    if (e.detail.xhr.status === 422) dialog.dataset.changed = "";
    // Escape. Fields for files have an event with the same name.
    dialog.addEventListener("cancel", (event) => {
      if (event.target !== dialog || !isChanged(dialog)) return;
      event.preventDefault();
      closeModal(dialog);
    });
    dialog.addEventListener("close", () => {
      dialog.remove();
      giveFocusBack();
    });
    dialog.showModal();
    // A group of options can't have the focus itself.
    (dialog.querySelector("fieldset[aria-invalid=true] input, [aria-invalid=true]:not(fieldset)") ??
      dialog.querySelector("input:not([type=hidden]), select, textarea"))?.focus();
  });

  document.addEventListener("htmx:confirm", (e) => {
    const { question, elt, issueRequest } = e.detail;
    if (!question) return;
    e.preventDefault();
    const pressed = elt.matches("form") ? elt.querySelector("[type=submit]") : elt;
    const chosen = elt.closest(".selection")?.querySelector("strong").textContent;
    ask(
      chosen ? question.replace("{count}", chosen) : question,
      pressed?.textContent || "OK",
      pressed?.classList.contains("danger") ? "danger" : "primary",
      () => elt.isConnected && issueRequest(true),
    );
  });

  // Rows chosen in a table.
  document.addEventListener("change", (e) => {
    const list = e.target.closest(".selectable");
    if (!list || !e.target.matches(".choice input")) return;
    const all = list.querySelector("[data-select-all]");
    const boxes = [...list.querySelectorAll(".choice [name]")];
    if (e.target === all) for (const box of boxes) box.checked = all.checked;
    const count = boxes.filter((box) => box.checked).length;
    all.checked = count > 0 && count === boxes.length;
    all.indeterminate = count > 0 && count < boxes.length;
    const bar = list.querySelector(".selection");
    bar.hidden = !count;
    bar.querySelector("strong").textContent = count;
  });

  // How much of a file has been sent. Once all of it has, the server is still busy with it.
  document.addEventListener("htmx:xhr:progress", (e) => {
    const bar = e.target.querySelector?.(":scope > .upload");
    const { loaded, total, lengthComputable } = e.detail;
    if (!bar || !lengthComputable) return;
    bar.hidden = false;
    if (loaded < total) bar.value = loaded / total;
    else bar.removeAttribute("value");
  });
  document.addEventListener("htmx:afterRequest", (e) => {
    const bar = e.target.querySelector?.(":scope > .upload");
    if (bar) bar.hidden = true;
  });

  const copy = async (button) => {
    const code = button.parentElement.querySelector("code");
    try {
      await navigator.clipboard.writeText(code.textContent);
      showToast("success", button.dataset.copied);
    } catch {
      // Without permission, at least it is ready for Ctrl+C.
      getSelection().selectAllChildren(code);
    }
  };

  // Autocomplete. The focus stays in the text, and the hidden field before it has the value.
  const optionsOf = (input) => document.getElementById(input.getAttribute("aria-controls"));
  const setActive = (input, option) => {
    const options = optionsOf(input);
    options.querySelector("[aria-selected=true]")?.setAttribute("aria-selected", "false");
    if (option) {
      option.id = `${options.id}-active`;
      for (const other of options.children) if (other !== option) other.removeAttribute("id");
      option.setAttribute("aria-selected", "true");
      option.scrollIntoView({ block: "nearest" });
      input.setAttribute("aria-activedescendant", option.id);
    } else input.removeAttribute("aria-activedescendant");
  };
  const showOptions = (input, open) => {
    optionsOf(input).hidden = !open;
    input.setAttribute("aria-expanded", open);
    setActive(input, null);
  };
  // Autocomplete::several: each one chosen, with its field and its button.
  const addChosen = (list, value, text) => {
    if ([...list.querySelectorAll("input")].some((other) => other.value === value)) return;
    const [item, span, field, button] = ["li", "span", "input", "button"].map((tag) => document.createElement(tag));
    span.textContent = text;
    field.type = "hidden";
    field.name = list.dataset.name;
    field.value = value;
    button.type = "button";
    button.textContent = "×";
    button.setAttribute("aria-label", `${list.dataset.remove} ${text}`);
    item.append(span, field, button);
    list.append(item);
    list.dataset.changed = "";
  };
  document.addEventListener("click", (e) => {
    const button = e.target.closest(".chosen button");
    if (!button) return;
    const list = button.closest(".chosen");
    button.parentElement.remove();
    list.dataset.changed = "";
    list.parentElement.querySelector("[role=combobox], .tag-text").focus();
  });

  // Site::quick_search.
  const quickSearch = document.getElementById("quick-search");
  const openSearch = () => {
    if (document.querySelector("dialog[open]")) return;
    quickSearch.querySelector("[role=combobox]").value = "";
    quickSearch.showModal();
  };
  if (quickSearch) {
    document.addEventListener("keydown", (e) => {
      if (e.key.toLowerCase() !== "k" || !(e.ctrlKey || e.metaKey) || e.altKey || e.shiftKey) return;
      e.preventDefault();
      openSearch();
    });
    document.addEventListener("click", (e) => {
      if (e.target.closest(".open-search")) openSearch();
      // Outside of it, which counts as itself.
      const { left, right, top, bottom } = quickSearch.getBoundingClientRect();
      const inside = e.clientX >= left && e.clientX <= right && e.clientY >= top && e.clientY <= bottom;
      if (e.target === quickSearch && !inside) quickSearch.close();
    });
  }

  const choose = (input, option) => {
    if (input.closest("#quick-search")) {
      const url = new URL(option.dataset.value, location.href);
      if (url.origin === location.origin) location.assign(url);
      return quickSearch.close();
    }
    const list = input.parentElement.querySelector(".chosen");
    if (list) {
      addChosen(list, option.dataset.value, option.textContent);
      input.value = "";
      return showOptions(input, false);
    }
    input.value = option.textContent;
    input.previousElementSibling.value = option.dataset.value;
    showOptions(input, false);
  };
  document.addEventListener("input", (e) => {
    if (!e.target.matches("[role=combobox]")) return;
    e.target.previousElementSibling.value = "";
    if (!e.target.value) showOptions(e.target, false);
  });
  document.addEventListener("htmx:afterSwap", (e) => {
    const input = e.detail.target.closest(".autocomplete")?.querySelector("[role=combobox]");
    if (!input || !e.detail.target.matches(".options")) return;
    // It can arrive late: after choosing, deleting the text or leaving.
    const waiting = document.activeElement === input && input.value && !input.previousElementSibling.value;
    showOptions(input, Boolean(waiting));
  });
  // Otherwise, pressing an option would take the focus away before choosing it.
  document.addEventListener("mousedown", (e) => {
    if (e.target.closest(".options")) e.preventDefault();
  });
  document.addEventListener("focusout", (e) => {
    // Going to another window keeps it as the active element: it will go on from there.
    if (!e.target.matches("[role=combobox]") || document.activeElement === e.target) return;
    showOptions(e.target, false);
    // Text that isn't an option would look as if it had been chosen.
    if (!e.target.previousElementSibling.value) e.target.value = "";
  });
  document.addEventListener("keydown", (e) => {
    const input = e.target;
    if (!input.matches?.("[role=combobox]") || optionsOf(input).hidden) return;
    const options = [...optionsOf(input).querySelectorAll("[data-value]")];
    const active = options.findIndex((option) => option.getAttribute("aria-selected") === "true");
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    if (step && options.length) {
      const from = active < 0 && step < 0 ? 0 : active;
      setActive(input, options[(from + step + options.length) % options.length]);
    } else if (e.key === "Enter" && active >= 0) choose(input, options[active]);
    else if (e.key === "Escape") showOptions(input, false);
    else return;
    e.preventDefault();
  });

  // If what had the focus was replaced, the keyboard goes on from what replaced it
  // instead of going back to the start of the page.
  const hadFocus = new WeakMap();
  // The button of a form is disabled while it is sent, and then the browser takes its focus away.
  const senders = new WeakMap();
  // Only its own request: with any other, whoever has left the button would be brought back to it.
  document.addEventListener("htmx:beforeRequest", ({ detail: { elt, xhr } }) => {
    if (document.activeElement?.form === elt) senders.set(xhr, document.activeElement);
  });
  const lostBy = (xhr) => {
    const sender = senders.get(xhr);
    return document.activeElement === document.body && sender?.matches("form [type=submit]") ? sender : null;
  };
  document.addEventListener("htmx:afterRequest", (e) => lostBy(e.detail.xhr)?.focus({ preventScroll: true }));
  document.addEventListener("htmx:beforeSwap", (e) => {
    const { target, xhr } = e.detail;
    const focused = lostBy(xhr) ?? document.activeElement;
    if (focused === document.body || !target.contains(focused)) return;
    const { parentElement: list, previousElementSibling: last } = target;
    // LoadMore: from the first of the new ones.
    const added = () => (last ? last.nextElementSibling : list.firstElementChild);
    hadFocus.set(xhr, target.matches(".load-more") ? added : null);
  });
  document.addEventListener("htmx:afterSettle", (e) => {
    const { xhr } = e.detail;
    if (!hadFocus.has(xhr) || document.activeElement !== document.body) return;
    const added = hadFocus.get(xhr);
    const elt = added ? added() : e.detail.elt;
    if (!elt?.isConnected || (!added && !elt.children.length)) return;
    elt.dataset.focus = "";
    elt.tabIndex = -1;
    elt.focus({ preventScroll: true });
  });

  // A list that reloaded on its own while someone was searching in it: the result is for the
  // new one. The events of htmx after the answer aren't heard here if what asked was in the old
  // one, such as the link of another page. What the old one asked for itself is of no use now, nor
  // what someone asked for before what has already arrived.
  let requests = 0;
  const asked = new WeakMap();
  const arrived = new Map();
  document.addEventListener("htmx:beforeRequest", ({ detail }) => {
    const order = ++requests;
    if (detail.elt !== detail.target) asked.set(detail.xhr, order);
    detail.xhr.addEventListener("readystatechange", () => {
      const { xhr, elt, target } = detail;
      if (xhr.readyState !== XMLHttpRequest.DONE || elt === target || !target?.id || target.isConnected) return;
      if (order < arrived.get(target.id)) return;
      detail.target = document.getElementById(target.id) ?? target;
    });
  });
  document.addEventListener("htmx:beforeSwap", ({ detail: { shouldSwap, target, xhr } }) => {
    if (shouldSwap && target.id && asked.has(xhr)) arrived.set(target.id, asked.get(xhr));
  });

  // Next to its button, or above if it doesn't fit below.
  const placeMenu = (menu) => {
    const button = document.querySelector(`[popovertarget="${CSS.escape(menu.id)}"]`).getBoundingClientRect();
    const { offsetWidth: width, offsetHeight: height } = menu;
    const above = button.bottom + height + 12 > innerHeight && button.top > height + 12;
    menu.style.left = `${Math.max(8, Math.min(button.left, document.documentElement.clientWidth - width - 8))}px`;
    menu.style.top = `${above ? button.top - height - 4 : button.bottom + 4}px`;
  };
  document.addEventListener("toggle", (e) => {
    if (e.target.matches(".menu") && e.newState === "open") placeMenu(e.target);
  }, true);
  const closeMenus = (e) => {
    for (const menu of document.querySelectorAll(".menu:popover-open")) {
      // When the window changes its size, or a phone is turned, the target is the window.
      if (e.target === window || !menu.contains(e.target)) menu.hidePopover();
    }
  };
  document.addEventListener("scroll", closeMenus, true);
  addEventListener("resize", closeMenus);

  const showFailed = (e) => {
    const lazy = e.detail.elt.closest?.(".lazy");
    if (!lazy) return;
    lazy.querySelector(".loading").hidden = true;
    lazy.querySelector(".failed").hidden = false;
  };
  document.addEventListener("htmx:responseError", showFailed);
  document.addEventListener("htmx:sendError", showFailed);

  // The language of what `Intl` writes: the one of whoever is looking or, if the application has
  // chosen its own, that one, as it is written in their country if it is also theirs.
  const chosen = document.documentElement.dataset.language;
  const locales = chosen ? [...navigator.languages.filter((language) => language.split("-")[0] === chosen), chosen] : [];

  // How long ago. Nothing after a week.
  const ago = (date) => {
    const minutes = Math.round((date - Date.now()) / 60000);
    if (minutes > 1 || minutes < -7 * 24 * 60) return;
    const format = new Intl.RelativeTimeFormat(locales, { numeric: "auto" });
    if (minutes > -1) return format.format(0, "second");
    if (minutes > -60) return format.format(minutes, "minute");
    if (minutes > -24 * 60) return format.format(Math.trunc(minutes / 60), "hour");
    // By the calendar: "yesterday" is the day before today.
    const days = new Date(date).setHours(0, 0, 0, 0) - new Date().setHours(0, 0, 0, 0);
    return format.format(Math.round(days / 86400000), "day");
  };
  const showTime = (time) => {
    // A day is the same in every time zone.
    const hasTime = time.dateTime.includes("T");
    const date = new Date(hasTime ? time.dateTime : `${time.dateTime}T00:00`);
    const text = hasTime
      ? date.toLocaleString(locales, { dateStyle: "medium", timeStyle: "short" })
      : date.toLocaleDateString(locales, { dateStyle: "medium" });
    const relative = hasTime && "relative" in time.dataset && ago(date);
    time.textContent = relative || text;
    if (relative) time.title = text;
  };
  // Also when the page loads.
  document.addEventListener("htmx:load", (e) => e.detail.elt.querySelectorAll("time[datetime]").forEach(showTime));
  setInterval(() => document.querySelectorAll("time[data-relative]").forEach(showTime), 60000);
  // On paper, how long ago it was means nothing.
  addEventListener("beforeprint", () => {
    for (const time of document.querySelectorAll("time[data-relative][title]")) time.textContent = time.title;
  });
  addEventListener("afterprint", () => document.querySelectorAll("time[data-relative]").forEach(showTime));

  const countText = (field) => {
    const counter = field.parentElement.querySelector(".counter");
    if (counter) counter.textContent = `${field.value.length} / ${field.maxLength}`;
  };
  document.addEventListener("input", (e) => {
    if (e.target.matches("textarea[maxlength]")) countText(e.target);
  });

  // Alert::closable, and Checklist. Without storage, it appears again on the next page.
  document.addEventListener("htmx:load", (e) => {
    for (const alert of allIn(e.detail.elt, ":is(.alert, .checklist)[data-key]")) {
      let closed = false;
      try {
        closed = localStorage.getItem(`zingy-closed-${alert.dataset.key}`) !== null;
      } catch {}
      alert.hidden = closed;
    }
  });
  document.addEventListener("click", (e) => {
    const alert = e.target.closest(".close-alert")?.parentElement;
    if (!alert) return;
    alert.hidden = true;
    try {
      localStorage.setItem(`zingy-closed-${alert.dataset.key}`, "");
    } catch {}
    // Its button is gone, and the keyboard would go back to the start.
    if (alert.matches(".alert")) (alert.closest("dialog") ?? document.querySelector("main"))?.focus({ preventScroll: true });
  });

  // The button has the text of what it will do next.
  const reveal = (button, show) => {
    const input = button.previousElementSibling;
    if (show === (input.type === "text")) return;
    input.type = show ? "text" : "password";
    [button.textContent, button.dataset.reveal] = [button.dataset.reveal, button.textContent];
  };
  // Hidden before it is sent, so that the browser doesn't remember it as any other text.
  document.addEventListener("submit", (e) => {
    for (const button of e.target.querySelectorAll("[data-reveal]")) reveal(button, false);
  }, true);

  const editInline = (form, open) => {
    const [value, row] = form.children;
    const input = row.querySelector("input");
    // What is saved, not what was rejected.
    input.defaultValue = input.value = value.textContent;
    value.hidden = open;
    row.hidden = !open;
    if (open) {
      input.focus();
      input.select();
    } else value.focus();
  };
  document.addEventListener("keydown", (e) => {
    const form = e.key === "Escape" && e.target.closest?.(".inline-edit");
    if (!form || form.lastElementChild.hidden) return;
    // Otherwise, it would close the modal it is in.
    e.preventDefault();
    editInline(form, false);
  });
  // Leaving without having changed anything closes it.
  document.addEventListener("focusout", (e) => {
    const form = e.target.closest?.(".inline-edit");
    const input = form?.querySelector("input");
    if (!e.relatedTarget || !input || form.contains(e.relatedTarget) || form.lastElementChild.hidden) return;
    if (input.value !== form.firstElementChild.textContent) return;
    form.firstElementChild.hidden = false;
    form.lastElementChild.hidden = true;
  });
  // Once saved, the keyboard goes on from the text, even if its list has reloaded meanwhile.
  let saving;
  document.addEventListener("htmx:beforeSwap", (e) => {
    const { target } = e.detail;
    if (target.matches?.(".inline-edit") && target.contains(document.activeElement)) saving = target.id;
  });
  document.addEventListener("htmx:load", () => {
    const form = saving && document.getElementById(saving);
    saving = undefined;
    if (form && form.lastElementChild.hidden) form.firstElementChild.focus();
  });

  const limitRange = (range) => {
    const [from, to] = range.querySelectorAll("input");
    from.max = to.value;
    to.min = from.value;
  };
  document.addEventListener("change", (e) => {
    const range = e.target.closest?.(".range");
    if (range) limitRange(range);
  });

  // PictureLink. With Ctrl or another button, it is a link like any other.
  document.addEventListener("click", (e) => {
    const link = e.target.closest("[data-picture]");
    if (!link || e.button || e.ctrlKey || e.metaKey || e.shiftKey || e.altKey) return;
    e.preventDefault();
    const [dialog, img, close] = ["dialog", "img", "button"].map((tag) => document.createElement(tag));
    dialog.className = "picture";
    dialog.setAttribute("aria-label", link.dataset.picture);
    img.alt = link.dataset.picture;
    close.type = "button";
    close.className = "button neutral";
    close.textContent = "×";
    close.setAttribute("aria-label", link.dataset.closeLabel);
    dialog.append(img, close);
    // Anywhere closes it, also outside.
    dialog.addEventListener("click", (event) => {
      if (!event.target.closest(".turn")) dialog.close();
    });
    dialog.addEventListener("close", () => dialog.remove());
    const gallery = link.closest(".gallery");
    img.addEventListener("error", () => {
      // There, its name stays, and the others can still be seen.
      if (gallery) return;
      dialog.close();
      showToast("danger", document.getElementById("toasts").dataset.failed);
    });
    img.src = link.href;
    document.body.append(dialog);
    if (gallery) addTurning(gallery, link, dialog);
    dialog.showModal();
  });

  // PageIndex. The address of each part comes from its title, so that it can be shared.
  const index = document.querySelector(".page-index");
  if (index) {
    for (const title of document.querySelectorAll("main h2")) {
      // Titles inside of a part.
      if (title.closest(".board, .calendar, dialog")) continue;
      if (!title.id) {
        const name = title.textContent.trim().toLowerCase().replace(/[^\p{L}\p{N}]+/gu, "-");
        let id = name;
        for (let n = 2; document.getElementById(id); n++) id = `${name}-${n}`;
        title.id = id;
      }
      const [item, link] = [document.createElement("li"), document.createElement("a")];
      link.href = `#${encodeURIComponent(title.id)}`;
      link.textContent = title.textContent;
      item.append(link);
      index.querySelector("ul").append(item);
    }
    index.hidden = !index.querySelector("li");
    // The browser looked for it before it had its name.
    if (location.hash.length > 1) {
      try {
        document.getElementById(decodeURIComponent(location.hash.slice(1)))?.scrollIntoView();
      } catch {}
    }
  }

  const describeSlider = (input) => {
    const text = input.value + input.dataset.unit;
    input.parentElement.querySelector("output").textContent = text;
    input.setAttribute("aria-valuetext", text);
  };
  document.addEventListener("input", (e) => {
    if (e.target.matches(".slider input")) describeSlider(e.target);
  });
  // After going back to a page or reloading it, the browser fills in the fields as they were left,
  // without an event.
  addEventListener("pageshow", () => {
    document.querySelectorAll("textarea[maxlength]").forEach(countText);
    document.querySelectorAll(".range").forEach(limitRange);
    document.querySelectorAll(".slider input").forEach(describeSlider);
  });

  // Table::column_choice. By name, because their order can change in another version.
  const hideColumns = (part, hidden) => {
    const { tHead, rows } = part.querySelector(".table > table");
    const boxes = [...part.querySelectorAll(".column-menu [data-column]")];
    // Also what the server sent, so that it doesn't count as a change to save.
    for (const box of boxes) box.checked = box.defaultChecked = !hidden.includes(box.value);
    const shown = tHead.rows[0].cells.length - boxes.filter((box) => !box.checked).length;
    for (const { cells } of rows) {
      // The title of a group, or the text when there are no rows.
      if (cells[0]?.hasAttribute("colspan")) cells[0].colSpan = shown;
      else for (const box of boxes) if (cells[box.dataset.column]) cells[box.dataset.column].hidden = !box.checked;
    }
  };
  const recallColumns = (elt) => {
    for (const part of [elt.closest(".with-columns"), ...elt.querySelectorAll(".with-columns")]) {
      if (!part) continue;
      let hidden;
      try {
        hidden = JSON.parse(localStorage.getItem(`zingy-columns-${part.dataset.key}`));
      } catch {}
      hideColumns(part, hidden ?? []);
    }
  };
  // Now and right after each swap, before it is drawn: htmx:load comes a bit later.
  recallColumns(document.body);
  document.addEventListener("htmx:afterSwap", (e) => recallColumns(e.target));
  document.addEventListener("htmx:load", (e) => recallColumns(e.target));
  document.addEventListener("change", (e) => {
    if (!e.target.matches(".column-menu [data-column]")) return;
    const part = e.target.closest(".with-columns");
    const boxes = [...part.querySelectorAll(".column-menu [data-column]")];
    const hidden = boxes.filter((box) => !box.checked).map((box) => box.value);
    hideColumns(part, hidden);
    try {
      localStorage.setItem(`zingy-columns-${part.dataset.key}`, JSON.stringify(hidden));
    } catch {}
  });

  // RepeatedFields. What refers to an id of the row must go on doing so once it has another.
  const references = ["for", "list", "aria-controls", "aria-describedby", "aria-labelledby", "popovertarget", "hx-target", "hx-include"];
  let addedRows = 0;
  const cloneRow = (list) => {
    const row = list.querySelector(":scope > template").content.firstElementChild.cloneNode(true);
    const suffix = `-${++addedRows}`;
    const ids = new Set();
    for (const elt of row.querySelectorAll("[id]")) {
      ids.add(elt.id);
      elt.id += suffix;
    }
    const rename = (word) => (ids.has(word.replace(/^#/, "")) ? word + suffix : word);
    for (const name of references) {
      for (const elt of row.querySelectorAll(`[${name}]`)) {
        elt.setAttribute(name, elt.getAttribute(name).split(" ").map(rename).join(" "));
      }
    }
    return row;
  };
  const updateRows = (list) => {
    const { row: text, min, max } = list.dataset;
    const rows = [...list.querySelector(":scope > .repeated-rows").children];
    rows.forEach((row, i) => {
      const remove = row.querySelector(":scope > .remove-row");
      row.setAttribute("aria-label", `${text} ${i + 1}`);
      remove.setAttribute("aria-label", `${remove.textContent}: ${text} ${i + 1}`);
      remove.disabled = rows.length <= Number(min);
    });
    list.querySelector(":scope > .add-row").disabled = rows.length >= Number(max ?? Infinity);
    list.dataset.changed = "";
  };
  document.addEventListener("click", (e) => {
    const button = e.target.closest(".add-row, .remove-row");
    if (!button) return;
    const list = button.closest(".repeated");
    let row;
    if (button.matches(".add-row")) {
      row = cloneRow(list);
      list.querySelector(":scope > .repeated-rows").append(row);
      htmx.process(row);
      // It arrived too: DateTimeField starts with this.
      htmx.trigger(row, "htmx:load");
    } else {
      const removed = button.closest(".repeated-row");
      // The one that takes its place or, if it was the last one, the one before.
      row = removed.nextElementSibling ?? removed.previousElementSibling;
      removed.remove();
    }
    updateRows(list);
    (row?.querySelector("input:not([type=hidden]), select, textarea") ?? list.querySelector(":scope > .add-row")).focus();
  });

  // CodeField. The cursor stays after the same digit.
  document.addEventListener("input", (e) => {
    if (!e.target.matches(".one-time-code")) return;
    const { value, selectionStart, dataset } = e.target;
    const digits = (text) => text.replace(/\D/g, "").slice(0, Number(dataset.digits));
    if (digits(value) === value) return;
    const cursor = digits(value.slice(0, selectionStart)).length;
    e.target.value = digits(value);
    e.target.setSelectionRange(cursor, cursor);
  });

  // Countdown: the two largest units, such as "2 hr 05 min".
  const timeLeft = (seconds) => {
    const units = [["day", 86400], ["hour", 3600], ["minute", 60], ["second", 1]];
    const first = units.findIndex(([, size]) => seconds >= size);
    return units.slice(first, first + 2).map(([unit, size], i) => {
      const amount = Math.floor(seconds / size);
      seconds %= size;
      const digits = i && unit !== "hour" ? 2 : 1;
      return new Intl.NumberFormat(locales, { style: "unit", unit, minimumIntegerDigits: digits }).format(amount);
    }).join(" ");
  };
  // From the clock each time, so that it is right after the computer sleeps. Returns if it is over.
  const countDown = (time) => {
    const seconds = Math.ceil((new Date(time.dateTime) - Date.now()) / 1000);
    const text = seconds > 0 ? timeLeft(seconds) : time.dataset.over;
    if (time.textContent !== text) time.textContent = text;
    return seconds <= 0;
  };
  document.addEventListener("htmx:load", (e) => {
    const arrived = [...e.detail.elt.querySelectorAll(".countdown")];
    if (e.detail.elt.matches(".countdown")) arrived.push(e.detail.elt);
    for (const time of arrived) {
      showTime(time);
      time.title = time.textContent;
      if (!countDown(time)) time.dataset.running = "";
    }
  });
  // One timer for all. It only finds the ones on the page, so there is nothing to clean up.
  setInterval(() => {
    for (const time of document.querySelectorAll(".countdown[data-running]")) {
      if (!countDown(time)) continue;
      delete time.dataset.running;
      if (time.dataset.event) document.body.dispatchEvent(new CustomEvent(time.dataset.event, { bubbles: true }));
    }
  }, 1000);
  // On paper, the date.
  addEventListener("beforeprint", () => {
    for (const time of document.querySelectorAll(".countdown[data-running]")) time.textContent = time.title;
  });

  // BackToTop. It appears once the title is a screen and a half above.
  document.addEventListener("htmx:load", (e) => {
    const title = document.querySelector("main h1");
    if (!title) return;
    for (const button of e.detail.elt.querySelectorAll(".back-to-top")) {
      new IntersectionObserver((entries) => {
        const { isIntersecting, boundingClientRect } = entries.at(-1);
        // Further down than the screen, such as with a long menu open, isn't above either.
        const hide = isIntersecting || boundingClientRect.top > 0;
        if (hide && document.activeElement === button) title.closest("main").focus({ preventScroll: true });
        button.hidden = hide;
      }, { rootMargin: "150% 0px 0px" }).observe(title);
    }
  });
  document.addEventListener("click", (e) => {
    if (!e.target.closest(".back-to-top")) return;
    document.querySelector("main").focus({ preventScroll: true });
    const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
    scrollTo({ top: 0, behavior: still ? "instant" : "smooth" });
  });

  // Shortcuts. Read each time, because another tab may have changed it.
  let shortcutsOff; // Only if the browser can't remember it.
  const areShortcutsOff = () => {
    if (shortcutsOff !== undefined) return shortcutsOff;
    try {
      return localStorage.getItem("zingy-shortcuts") === "off";
    } catch {
      return false;
    }
  };
  const showShortcuts = (shortcuts) => {
    shortcuts.querySelector("[role=switch]").checked = !areShortcutsOff();
    shortcuts.querySelector("dialog").showModal();
  };
  document.addEventListener("click", (e) => {
    const button = e.target.closest(".shortcuts > .help");
    if (button) showShortcuts(button.parentElement);
  });
  document.addEventListener("change", (e) => {
    if (!e.target.matches(".shortcuts [role=switch]")) return;
    const off = !e.target.checked;
    try {
      if (off) localStorage.setItem("zingy-shortcuts", "off");
      else localStorage.removeItem("zingy-shortcuts");
      shortcutsOff = undefined;
    } catch {
      shortcutsOff = off;
    }
  });
  document.addEventListener("keydown", (e) => {
    const shortcuts = document.querySelector(".shortcuts");
    if (!shortcuts || e.defaultPrevented || e.repeat || e.ctrlKey || e.altKey || e.metaKey) return;
    // In a checkbox nothing is typed.
    if (e.target.isContentEditable ||
      e.target.closest?.("input:not([type=checkbox], [type=radio]), textarea, select, [role=combobox]")) return;
    // The toasts stay open, even without any.
    if (document.querySelector("dialog[open], :popover-open:not(#toasts)") || areShortcutsOff()) return;
    if (e.key === "?") {
      e.preventDefault();
      return showShortcuts(shortcuts);
    }
    // With Caps Lock too.
    const key = e.key.toLowerCase();
    const item = [...shortcuts.querySelectorAll("[data-key]")].find((li) => li.dataset.key.toLowerCase() === key);
    if (!item) return;
    const { action, to } = item.dataset;
    const elt = action === "link" || document.querySelector(to);
    if (!elt) return;
    // Otherwise, the key would be typed in the field, or Firefox would search with "/".
    e.preventDefault();
    if (action === "link") location.assign(to);
    else if (action === "click") elt.click();
    else {
      elt.focus();
      elt.select?.();
    }
  });

  // Gallery: from one picture to the others. After the last one comes the first.
  const addTurning = (gallery, link, dialog) => {
    const links = [...gallery.querySelectorAll("[data-picture]")];
    if (links.length < 2) return;
    const [bar, previous, text, next] = ["div", "button", "p", "button"].map((tag) => document.createElement(tag));
    let at = links.indexOf(link);
    const describe = () => {
      const position = gallery.dataset.position.replace("{number}", at + 1).replace("{total}", links.length);
      text.textContent = `${position} · ${links[at].dataset.picture}`;
    };
    const turn = (step) => {
      at = (at + step + links.length) % links.length;
      const { href, dataset } = links[at];
      // A new one: the same one would show the last picture until this one arrives.
      dialog.querySelector("img").replaceWith(Object.assign(new Image(), { alt: dataset.picture, src: href }));
      dialog.setAttribute("aria-label", dataset.picture);
      describe();
    };
    for (const [button, name, step] of [[previous, "previous", -1], [next, "next", 1]]) {
      button.type = "button";
      button.className = "button neutral";
      button.textContent = gallery.dataset[name];
      button.addEventListener("click", () => turn(step));
    }
    // On the document: pressing the text leaves nothing with the focus.
    const onKey = (e) => {
      const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key];
      if (!step || e.ctrlKey || e.metaKey || e.shiftKey || e.altKey) return;
      e.preventDefault();
      turn(step);
    };
    document.addEventListener("keydown", onKey);
    dialog.addEventListener("close", () => document.removeEventListener("keydown", onKey));
    bar.className = "turn";
    text.setAttribute("aria-live", "polite");
    describe();
    bar.append(previous, text, next);
    dialog.append(bar);
  };

  // SplitView. What arrived is marked in the list, and the keyboard goes on from it or, after
  // going back, from its link.
  document.addEventListener("htmx:load", (e) => {
    const detail = e.detail.elt;
    const view = detail.matches(".split-detail") && detail.closest(".split-view");
    if (!view) return;
    const links = [...view.querySelectorAll(":scope > nav a")];
    const before = links.find((link) => link.hasAttribute("aria-current"));
    const chosen = links.find((link) => link.getAttribute("href") === detail.dataset.url);
    // It only reloaded.
    if (chosen === before) return;
    before?.removeAttribute("aria-current");
    chosen?.setAttribute("aria-current", "true");
    (detail.dataset.url ? detail : before).focus();
  });
  // Otherwise, htmx would open it here instead of in another tab.
  document.addEventListener("click", (e) => {
    if ((e.ctrlKey || e.metaKey || e.shiftKey) && e.target.closest?.(".split-view a[hx-push-url]")) e.stopPropagation();
  }, true);

  // Banner. Once closed, the keyboard goes on from the page below it.
  document.addEventListener("click", (e) => {
    const banner = e.target.closest(".banner > .close-alert")?.parentElement;
    if (banner && !banner.closest("main")) document.querySelector("main").focus({ preventScroll: true });
  });

  // Texts with {names}. All at once, because what replaces them may have braces too.
  const fill = (text, values) => text.replace(/\{(\w+)\}/g, (all, name) => values[name] ?? all);
  // The same text twice in a row wouldn't be read again.
  const announce = (part, text) => {
    const status = part.querySelector("[role=status]");
    status.textContent = status.textContent === text ? `${text}\u00a0` : text;
  };
  const allIn = (elt, selector) => [...(elt.matches(selector) ? [elt] : []), ...elt.querySelectorAll(selector)];

  // SortableList. It is always the others that move around the one chosen: taking it out of
  // the page, even for a moment, would lose the focus or the finger that drags it.
  const orderChanged = (item) => {
    const list = item.closest(".sortable");
    const items = [...item.parentElement.children];
    items.forEach((li, i) => {
      li.querySelector("[data-move=up]").setAttribute("aria-disabled", i === 0);
      li.querySelector("[data-move=down]").setAttribute("aria-disabled", i === items.length - 1);
    });
    const position = items.indexOf(item) + 1;
    announce(list, fill(list.dataset.moved, { item: item.querySelector(".name").textContent, position, count: items.length }));
    list.dataset.changed = "";
    list.dispatchEvent(new Event("change", { bubbles: true }));
  };
  document.addEventListener("click", (e) => {
    const button = e.target.closest(".sortable [data-move]");
    if (!button || button.getAttribute("aria-disabled") === "true") return;
    const item = button.closest("li");
    if (button.dataset.move === "up") item.after(item.previousElementSibling);
    else item.before(item.nextElementSibling);
    item.scrollIntoView({ block: "nearest" });
    orderChanged(item);
  });
  let drag;
  document.addEventListener("pointerdown", (e) => {
    const handle = e.target.closest?.(".sortable .handle");
    if (!handle || e.button || !e.isPrimary) return;
    const item = handle.closest("li");
    drag = { pointer: e.pointerId, item, order: [...item.parentElement.children] };
    item.classList.add("dragging");
    handle.setPointerCapture(e.pointerId);
  });
  document.addEventListener("pointermove", (e) => {
    if (!drag || e.pointerId !== drag.pointer) return;
    const { item } = drag;
    const middle = (li) => {
      const { top, height } = li.getBoundingClientRect();
      return top + height / 2;
    };
    const before = item.previousElementSibling;
    let other;
    while ((other = item.nextElementSibling) && e.clientY > middle(other)) item.before(other);
    while ((other = item.previousElementSibling) && e.clientY < middle(other)) item.after(other);
    if (item.previousElementSibling !== before) item.scrollIntoView({ block: "nearest" });
  });
  const endDrag = (e) => {
    if (!drag || e.pointerId !== drag.pointer) return;
    const { item, order } = drag;
    drag = undefined;
    item.classList.remove("dragging");
    // The list may have been replaced meanwhile.
    if (!item.isConnected) return;
    const list = item.parentElement;
    if (e.type === "pointercancel") list.append(...order);
    else if (order.some((li, i) => li !== list.children[i])) orderChanged(item);
  };
  document.addEventListener("pointerup", endDrag);
  document.addEventListener("pointercancel", endDrag);
  // SortableList::save.
  document.addEventListener("htmx:afterRequest", (e) => {
    if (e.target.matches?.(".sortable")) e.target.toggleAttribute("data-changed", !e.detail.successful);
  });

  // ChoiceGrid. The disabled ones only count if there are no others: choosing.rs does the same.
  const boxesOf = (all) => {
    const title = all.closest("th");
    const cells = title.scope === "row" ? [...title.parentElement.cells].slice(1)
      : [...title.closest("table").tBodies[0].rows].map((row) => row.cells[title.cellIndex]);
    const boxes = cells.map((cell) => cell.querySelector("input"));
    const free = boxes.filter((box) => !box.disabled);
    return free.length ? free : boxes;
  };
  const updateGrid = (grid) => {
    for (const all of grid.querySelectorAll("th input")) {
      const boxes = boxesOf(all);
      const count = boxes.filter((box) => box.checked).length;
      all.checked = count > 0 && count === boxes.length;
      all.indeterminate = count > 0 && count < boxes.length;
    }
  };
  document.addEventListener("htmx:load", (e) => allIn(e.detail.elt, ".choice-grid").forEach(updateGrid));
  document.addEventListener("change", (e) => {
    const grid = e.target.closest?.(".choice-grid");
    if (!grid) return;
    if (e.target.matches("th input")) for (const box of boxesOf(e.target)) box.checked = e.target.checked;
    updateGrid(grid);
  });

  // TransferList. Each option gets a hidden field, which is what is sent while it is chosen, and
  // its checkbox only marks it to be moved. Marks and searches aren't changes to save, so they
  // also become the default.
  document.addEventListener("htmx:load", (e) => {
    for (const box of allIn(e.detail.elt, ".transfer").flatMap((transfer) => [...transfer.querySelectorAll("li input")])) {
      const field = document.createElement("input");
      field.type = "hidden";
      field.name = box.name;
      field.value = box.value;
      field.disabled = !box.closest("[data-chosen]");
      box.removeAttribute("name");
      box.checked = box.defaultChecked = false;
      box.after(field);
    }
  });
  const updateSide = (side) => {
    side.querySelector(".badge").textContent = side.querySelectorAll("li").length;
    side.querySelector(".button").disabled = !side.querySelector("li :checked");
  };
  const moveOptions = (from, moved) => {
    const transfer = from.closest(".transfer");
    const to = [...transfer.querySelectorAll(".transfer-side")].find((side) => side !== from);
    const list = to.querySelector("ul");
    const order = (li) => Number(li.dataset.order);
    // The keyboard goes on from the one that takes its place or, if there are no more, from the
    // one before. If none is left, it goes with them.
    const moving = new Set(moved);
    const rest = [...from.querySelectorAll("li:not([hidden])")].filter((li) => !moving.has(li));
    const next = rest.find((li) => order(li) > order(moved.at(-1))) ?? rest.at(-1) ?? moved[0];
    for (const li of moved) {
      const [box, field] = li.querySelectorAll("input");
      box.checked = box.defaultChecked = false;
      field.disabled = !("chosen" in to.dataset);
      // In sight, even if it isn't what was being searched there.
      li.hidden = false;
    }
    list.append(...[...list.children, ...moved].sort((a, b) => order(a) - order(b)));
    updateSide(from);
    updateSide(to);
    next.querySelector("input").focus();
    announce(transfer, fill(transfer.dataset.moved, { count: moved.length, list: to.getAttribute("aria-label") }));
    transfer.dataset.changed = "";
    transfer.dispatchEvent(new Event("change", { bubbles: true }));
  };
  document.addEventListener("click", (e) => {
    const side = e.target.closest(".transfer-side > .button")?.parentElement;
    if (side) moveOptions(side, [...side.querySelectorAll("li")].filter((li) => li.querySelector(":checked")));
  });
  // Its two clicks have left the mark as it was.
  document.addEventListener("dblclick", (e) => {
    const item = e.target.closest(".transfer li");
    if (item) moveOptions(item.closest(".transfer-side"), [item]);
  });
  document.addEventListener("change", (e) => {
    if (!e.target.matches(".transfer li input")) return;
    e.target.defaultChecked = e.target.checked;
    updateSide(e.target.closest(".transfer-side"));
  });
  // Without accents, to find them either way.
  const plain = (text) => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase().trim();
  document.addEventListener("input", (e) => {
    if (!e.target.matches(".transfer [type=search]")) return;
    e.target.defaultValue = e.target.value;
    const searched = plain(e.target.value);
    for (const li of e.target.closest(".transfer-side").querySelectorAll("li")) {
      // The marked ones stay in sight, since the button moves them too.
      li.hidden = !li.querySelector(":checked") && !plain(li.textContent).includes(searched);
    }
  });
  // It would send the form.
  document.addEventListener("keydown", (e) => {
    if (e.key === "Enter" && e.target.matches?.(".transfer [type=search]")) e.preventDefault();
  });

  // Wizard. Its buttons go next to the one that sends, which only appears in the last step.
  const stepsOf = (wizard) => [...wizard.querySelectorAll(":scope > fieldset")];
  const showStep = (wizard, current) => {
    const form = wizard.closest("form");
    const last = current === stepsOf(wizard).length - 1;
    wizard.dataset.current = current;
    stepsOf(wizard).forEach((step, i) => step.hidden = i !== current);
    wizard.querySelectorAll(":scope > .wizard-steps li").forEach((item, i) => {
      item.classList.toggle("done", i < current);
      if (i === current) item.setAttribute("aria-current", "step");
      else item.removeAttribute("aria-current");
    });
    form.querySelector(".wizard-back").hidden = current === 0;
    form.querySelector(".wizard-next").hidden = last;
    for (const button of form.querySelectorAll("[type=submit]")) button.hidden = !last;
  };
  // Firefox can't give the focus to a title that hasn't been drawn yet.
  const focusTitle = (step) => {
    const title = step.querySelector(":scope > legend");
    title.getBoundingClientRect();
    title.focus();
  };
  let movedAt = -Infinity;
  const moveStep = (wizard, by) => {
    const next = Number(wizard.dataset.current) + by;
    const fields = [...stepsOf(wizard)[next - by].querySelectorAll("input, select, textarea")];
    // One that isn't in sight, such as in a closed Details, can't say what is wrong: the server will.
    if (by > 0 && !fields.every((field) => !field.checkVisibility() || field.reportValidity())) return;
    showStep(wizard, next);
    movedAt = performance.now();
    focusTitle(stepsOf(wizard)[next]);
  };
  const openWizards = (elt) => {
    for (const wizard of elt.querySelectorAll(".wizard:not([data-current])")) {
      const submit = wizard.closest("form")?.querySelector("[type=submit]");
      if (!submit) continue;
      submit.before(...wizard.querySelector(":scope > .wizard-buttons").children);
      wizard.querySelector(":scope > .wizard-steps").hidden = false;
      const wrong = stepsOf(wizard).findIndex((step) => step.querySelector("[aria-invalid=true], .error"));
      const focused = document.activeElement;
      showStep(wizard, Math.max(wrong, 0));
      if (wizard.contains(focused) && focused.closest("fieldset[hidden]")) {
        focusTitle(wizard.querySelector(":scope > fieldset:not([hidden])"));
      }
    }
  };
  // Now and right after each swap, before it is drawn.
  openWizards(document.body);
  document.addEventListener("htmx:afterSwap", (e) => openWizards(e.target));
  document.addEventListener("htmx:load", (e) => openWizards(e.detail.elt));
  document.addEventListener("click", (e) => {
    const button = e.target.closest(".wizard-back, .wizard-next");
    if (button) moveStep(button.closest("form").querySelector(".wizard"), button.matches(".wizard-next") ? 1 : -1);
  });
  // Enter in a field sends the form, even with its button hidden. Before htmx finds out.
  document.addEventListener("submit", (e) => {
    const wizard = e.target.querySelector(".wizard[data-current]");
    if (!wizard) return;
    const last = e.target.querySelector(".wizard-next").hidden;
    // The second click of a double one on "Next" falls on the button that has taken its place.
    if (last && performance.now() - movedAt > 500) return;
    e.preventDefault();
    e.stopPropagation();
    if (!last) moveStep(wizard, 1);
  }, true);

  // DateTimeField. The field is in local time, and the hidden one after it, in UTC.
  const toMinute = (date) => date.toISOString().replace(/:\d\d\.\d+Z$/, "");
  const toLocal = (utc) => {
    if (!utc) return "";
    const date = new Date(`${utc}Z`);
    return toMinute(new Date(date - date.getTimezoneOffset() * 60000));
  };
  const toUtc = (local) => {
    const date = new Date(local);
    // Nothing or, with a year of too many digits, something that the server will reject.
    return isNaN(date) ? local : `${toMinute(date)}Z`;
  };
  document.addEventListener("htmx:load", (e) => {
    for (const input of e.detail.elt.querySelectorAll(".date-time input[type=datetime-local][name]")) {
      const utc = input.defaultValue;
      const hidden = document.createElement("input");
      hidden.type = "hidden";
      hidden.name = input.name;
      hidden.value = input.dataset.utc = utc && `${utc}Z`;
      input.removeAttribute("name");
      input.after(hidden);
      for (const limit of ["min", "max"]) if (input[limit]) input[limit] = toLocal(input[limit]);
      // Also what the server sent, so that it doesn't count as a change to save.
      input.value = input.defaultValue = toLocal(utc);
      const zone = new Intl.DateTimeFormat(locales, { timeZoneName: "longGeneric" }).formatToParts();
      input.parentElement.querySelector(".hint").textContent = zone.find((part) => part.type === "timeZoneName").value;
    }
  });
  // Before the form finds out, in case it is sent with each change.
  document.addEventListener("input", (e) => {
    if (!e.target.matches(".date-time input")) return;
    const { value, defaultValue, dataset, nextElementSibling: hidden } = e.target;
    // When clocks go back, an hour happens twice: without changes, the same one is sent.
    hidden.value = value === defaultValue ? dataset.utc : toUtc(value);
  }, true);

  // PasswordStrength, from 1 to 4. By how many characters are left without the ones that are
  // easy to guess, because length matters more than symbols.
  const rate = (password, others) => {
    const rows = ["qwertyuiop", "asdfghjkl", "zxcvbnm", "1234567890", "abcdefghijklmnopqrstuvwxyz"];
    // More than enough, and a longer one would take long to compare.
    let text = [...password.toLowerCase()].slice(0, 128).join("");
    const known = others.map((other) => other.toLowerCase())
      .flatMap((other) => [other, ...other.split(/[^\p{L}\p{N}]+/u)]).filter((word) => word.length > 3);
    for (const word of known.sort((a, b) => b.length - a.length)) text = text.replaceAll(word, " ");
    const left = [...text.replace(/(.+?)\1+/gu, "$1")];
    // From the third one on, such as the "c" in "abc" or the "7" in "987".
    const follows = (i) => i > 1 && rows.some((row) => {
      const three = left.slice(i - 2, i + 1);
      return row.includes(three.join("")) || row.includes(three.reverse().join(""));
    });
    const count = Math.min(left.filter((_, i) => !follows(i)).length, new Set(left).size * 2);
    return count < 8 ? 1 : count < 12 ? 2 : count < 16 ? 3 : 4;
  };
  let announcing;
  document.addEventListener("input", (e) => {
    const { form, name } = e.target;
    if (!form || !name) return;
    for (const part of form.querySelectorAll(".password-strength")) {
      const { field, avoid } = part.dataset;
      const names = avoid.split(" ").filter(Boolean);
      if (![field, ...names].includes(name)) continue;
      const [shown, status] = part.children;
      const password = form.elements[field]?.value ?? "";
      const level = password && rate(password, names.map((other) => form.elements[other]?.value ?? ""));
      shown.hidden = !password;
      shown.querySelector("meter").value = level;
      const texts = [...shown.querySelectorAll("span")];
      texts.forEach((text, i) => text.hidden = i !== level - 1);
      const text = texts[level - 1]?.textContent ?? "";
      // Without interrupting whoever is typing, and only if it is something else.
      clearTimeout(announcing);
      announcing = setTimeout(() => {
        if (status.textContent !== text) status.textContent = text;
      }, 1000);
    }
  });

  // MoneyField. The field is as people write it, and the hidden one after it, a plain number.
  // Digits go as text or BigInt, since a number would round the longest ones. The separators are
  // always those of whoever types: the language doesn't say them, since each country has its own.
  const moneyFormat = new Intl.NumberFormat([], { useGrouping: "always", numberingSystem: "latn" });
  const [moneyGroup, moneyPoint] = ["group", "decimal"].map((type) =>
    moneyFormat.formatToParts(1234567.5).find((part) => part.type === type).value);
  // Any space or apostrophe between digits counts as the same separator.
  const spaced = (text) => text.replace(/[\s'’]/g, " ");
  // Such as "1234.50", nothing if it is empty, or null if it can't be understood.
  const readMoney = (text, { currency, decimals }) => {
    const clean = spaced(text.replace(currency, "").replace(/\p{Sc}/gu, "")).trim().replace(/^[-−] */, "-");
    if (!clean) return "";
    const [, sign, number] = /^(-?)([\d., ]*\d[., ]*)$/.exec(clean) ?? [];
    if (!number) return null;
    const read = (group, point) => {
      const [whole, fraction = "", more] = number.split(point);
      const grouped = new RegExp(`^[1-9]\\d{0,2}([${group}]\\d{2,3})*[${group}]\\d{3}$`);
      if (more !== undefined || !/^\d*$/.test(fraction) || fraction.length > Number(decimals)) return null;
      if (!/^\d*$/.test(whole) && !grouped.test(whole)) return null;
      const digits = BigInt(whole.replaceAll(group, ""));
      return sign + digits + (Number(decimals) ? `.${fraction.padEnd(Number(decimals), "0")}` : "");
    };
    const own = read(spaced(moneyGroup), moneyPoint);
    // Pasted from somewhere else. "1.234" could be a thousand or a bit more than one.
    if (own !== null || /^[1-9]\d{0,2}[.,]\d{3}$/.test(number)) return own;
    const others = [[",", "."], [".", ","], [" ", "."], [" ", ","]];
    return others.map((separators) => read(...separators)).find((plain) => plain !== null) ?? null;
  };
  const showMoney = (input, grouped) => {
    const { value: plain } = input.nextElementSibling;
    const [, sign, whole, fraction = ""] = /^(-?)(\d+)(?:\.(\d+))?$/.exec(plain) ?? [];
    // What isn't an amount stays as it was typed.
    if (whole && fraction.length === Number(input.dataset.decimals)) {
      const text = sign + (grouped ? moneyFormat.format(BigInt(whole)) : whole) + (fraction && moneyPoint + fraction);
      if (input.value !== text) input.value = text;
    }
    // Written in another way, the same amount isn't a change to save.
    input.defaultValue = plain === input.dataset.sent ? input.value : input.dataset.sent;
  };
  const checkMoney = (input) => {
    const plain = readMoney(input.value, input.dataset);
    // The browser has the texts for the limits, in its language.
    const number = Object.assign(document.createElement("input"), { type: "number", step: "any", min: input.min, max: input.max, value: plain ?? "" });
    input.setCustomValidity(plain === null ? input.dataset.invalid : number.validationMessage);
    return plain;
  };
  document.addEventListener("htmx:load", (e) => {
    for (const input of e.detail.elt.querySelectorAll(".money input[type=number][name]")) {
      const hidden = document.createElement("input");
      hidden.type = "hidden";
      hidden.name = input.name;
      hidden.value = input.dataset.sent = input.defaultValue;
      input.removeAttribute("name");
      input.after(hidden);
      input.type = "text";
      // On phones, the keyboard for numbers may not have the minus sign.
      if (Number(input.min || -1) >= 0) input.inputMode = Number(input.dataset.decimals) ? "decimal" : "numeric";
      // What isn't a number was left out until now.
      input.value = input.defaultValue;
      showMoney(input, input !== document.activeElement);
      checkMoney(input);
    }
  });
  // Before the form finds out, in case it is sent with each change.
  document.addEventListener("input", (e) => {
    if (!e.target.matches(".money input")) return;
    const { value, dataset, nextElementSibling: hidden } = e.target;
    // The server must not understand what wasn't clear here, such as "1.234".
    hidden.value = checkMoney(e.target) ?? value.trim().replace(/^[-.\d]+$/, "$&?");
    e.target.defaultValue = hidden.value === dataset.sent ? value : dataset.sent;
  }, true);
  // Without separators while it is typed: they would be left in the wrong place.
  document.addEventListener("focusin", (e) => {
    if (!e.target.matches(".money input[type=text]")) return;
    const { value, selectionStart, selectionEnd } = e.target;
    showMoney(e.target, false);
    // Tab selects it all.
    if (value && selectionStart === 0 && selectionEnd === value.length) e.target.select();
  });
  document.addEventListener("focusout", (e) => {
    if (e.target.matches(".money input[type=text]")) showMoney(e.target, true);
  });

  // TimeRange: how long it is, such as "2 hr 30 min".
  const showLength = (range) => {
    const [from, to] = range.querySelectorAll("input");
    const { overnight, nextDay, wrong } = range.dataset;
    const minute = ({ value }) => Number(value.slice(0, 2)) * 60 + Number(value.slice(3, 5));
    let length = minute(to) - minute(from);
    const isNextDay = length < 0 && overnight !== undefined;
    if (isNextDay) length += 24 * 60;
    const complete = from.value && to.value;
    const isWrong = complete && length <= 0;
    const parts = [["hour", Math.floor(length / 60)], ["minute", length % 60]].filter(([, amount]) => amount)
      .map(([unit, amount]) => new Intl.NumberFormat(locales, { style: "unit", unit }).format(amount)).join(" ");
    const text = !complete ? "" : isWrong ? wrong : isNextDay ? `${parts}, ${nextDay}` : parts;
    const status = range.querySelector("[role=status]");
    if (status.textContent !== text) status.textContent = text;
    to.setCustomValidity(isWrong ? wrong : "");
  };
  document.addEventListener("htmx:load", (e) => e.detail.elt.querySelectorAll(".time-range").forEach(showLength));
  document.addEventListener("input", (e) => {
    const range = e.target.closest(".time-range");
    if (range) showLength(range);
  });

  // NotificationBell. It asks for the notices each time it opens. What arrives changes its size.
  const bellSizes = new ResizeObserver((entries) => {
    for (const { target } of entries) if (target.matches(":popover-open")) placeMenu(target);
  });
  document.addEventListener("toggle", (e) => {
    const panel = e.target;
    if (!panel.matches(".bell-panel")) return;
    if (e.newState !== "open") return bellSizes.unobserve(panel);
    bellSizes.observe(panel);
    const content = panel.querySelector(".bell-content");
    content.replaceChildren(panel.querySelector("template").content.cloneNode(true));
    htmx.process(content);
  }, true);

  // Tour. Each time, it looks for what a step shows: it may have been replaced or hidden.
  const shownBy = (step) => [...document.querySelectorAll(step.dataset.selector)].find((elt) => {
    const { width, height } = elt.getBoundingClientRect();
    return width && height && elt.checkVisibility({ visibilityProperty: true });
  });
  const currentStep = (dialog) => dialog.querySelector(".tour-step:not([hidden])");
  // The box goes below, above or, if it doesn't fit, over the end of what it shows.
  const placeTour = (dialog) => {
    const [mark, box] = dialog.children;
    const target = shownBy(currentStep(dialog));
    mark.hidden = !target;
    const { offsetWidth: width, offsetHeight: height } = box;
    const page = document.documentElement.clientWidth;
    let [left, top] = [(page - width) / 2, (innerHeight - height) / 2];
    if (target) {
      const shown = target.getBoundingClientRect();
      mark.style.left = `${shown.left - 4}px`;
      mark.style.top = `${shown.top - 4}px`;
      mark.style.width = `${shown.width + 8}px`;
      mark.style.height = `${shown.height + 8}px`;
      left = shown.left;
      top = shown.bottom + 12;
      if (top + height + 8 > innerHeight) top = shown.top - height - 12;
      if (top < 8 && shown.bottom > 0) top = innerHeight - height - 8;
    }
    box.style.left = `${Math.max(8, Math.min(left, page - width - 8))}px`;
    box.style.top = `${Math.max(8, Math.min(top, innerHeight - height - 8))}px`;
  };
  const stepsOfTour = (dialog) => {
    const current = currentStep(dialog);
    return [...dialog.querySelectorAll(".tour-step")].filter((step) => step === current || shownBy(step));
  };
  const showTourStep = (dialog, chosen) => {
    for (const step of dialog.querySelectorAll(".tour-step")) step.hidden = step !== chosen;
    const steps = stepsOfTour(dialog);
    const at = steps.indexOf(chosen);
    const [position, back, next] = dialog.querySelector(".row").children;
    position.textContent = fill(position.dataset.text, { number: at + 1, total: steps.length });
    next.textContent = at === steps.length - 1 ? next.dataset.done : next.dataset.next;
    back.hidden = at === 0;
    if (back.hidden || document.activeElement !== back) next.focus({ preventScroll: true });
    const target = shownBy(chosen);
    const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
    // From its start if it is too tall to leave room for the box.
    const tall = target?.getBoundingClientRect().height > innerHeight / 3;
    target?.scrollIntoView({ block: tall ? "start" : "center", inline: "nearest", behavior: still ? "instant" : "smooth" });
    placeTour(dialog);
  };
  const startTour = (tour) => {
    const dialog = tour.querySelector("dialog");
    for (const step of dialog.querySelectorAll(".tour-step")) step.hidden = true;
    const [first] = stepsOfTour(dialog);
    if (!first || document.querySelector("dialog[open]")) return;
    dialog.showModal();
    showTourStep(dialog, first);
  };
  document.addEventListener("click", (e) => {
    if (e.target.closest(".tour-start")) return startTour(e.target.closest(".tour"));
    const button = e.target.closest(".tour-back, .tour-next");
    if (!button) return;
    const dialog = button.closest("dialog");
    const steps = stepsOfTour(dialog);
    const step = steps[steps.indexOf(currentStep(dialog)) + (button.matches(".tour-back") ? -1 : 1)];
    if (step) showTourStep(dialog, step);
    else if (button.matches(".tour-next")) dialog.close();
  });
  document.addEventListener("htmx:load", (e) => {
    const [tour] = allIn(e.detail.elt, ".tour");
    if (!tour) return;
    try {
      if (localStorage.getItem(`zingy-tour-${tour.dataset.key}`) === null) startTour(tour);
    } catch {
      // Without storage, it would start on every visit.
    }
  });
  // Any way of closing it.
  document.addEventListener("close", (e) => {
    if (!e.target.matches(".tour > dialog")) return;
    try {
      localStorage.setItem(`zingy-tour-${e.target.parentElement.dataset.key}`, "");
    } catch {}
  }, true);
  const followTour = () => {
    const dialog = document.querySelector(".tour > dialog[open]");
    if (dialog) placeTour(dialog);
  };
  document.addEventListener("scroll", followTour, true);
  document.addEventListener("htmx:afterSettle", followTour);
  addEventListener("resize", followTour);

  // Checklist: Alert::closable does the rest.
  document.addEventListener("click", (e) => {
    if (e.target.closest(".checklist > .close-alert")) document.querySelector("main").focus({ preventScroll: true });
  });

  // ReadMore. What is cut is still in the page: only its height changes.
  const showAll = (part, all) => {
    if (part.classList.contains("open") === all) return;
    const [box, button] = part.children;
    // The browser moves what is inside to show something that it found or that has the focus.
    const top = box.scrollTop;
    part.classList.toggle("open", all);
    part.classList.toggle("cut", !all);
    [button.textContent, button.dataset.other] = [button.dataset.other, button.textContent];
    if (top) (part.closest("dialog") ?? window).scrollBy(0, top);
  };
  const cutLong = (part) => {
    const [box, button] = part.children;
    const { lines } = part.dataset;
    const fits = box.firstElementChild.offsetHeight <= lines * parseFloat(getComputedStyle(box).lineHeight) + 1;
    box.style.setProperty("--lines", lines);
    button.hidden = fits;
    // What someone is using, or came to see, isn't hidden from them.
    if (!fits && !part.classList.contains("cut") && box.querySelector(":focus, :target")) showAll(part, true);
    part.classList.toggle("cut", !fits && !part.classList.contains("open"));
  };
  // Also when the window changes, a picture loads or the tab where it is opens.
  const heights = new ResizeObserver((entries) => entries.forEach(({ target }) => cutLong(target.closest(".read-more"))));
  const cutAll = (elt) => allIn(elt, ".read-more").forEach((part) => {
    cutLong(part);
    heights.observe(part.firstElementChild.firstElementChild);
  });
  // Now and right after each swap, before it is drawn.
  cutAll(document.body);
  document.addEventListener("htmx:afterSwap", (e) => cutAll(e.target));
  document.addEventListener("htmx:load", (e) => cutAll(e.detail.elt));
  document.addEventListener("click", (e) => {
    const button = e.target.closest(".read-more > .button");
    if (!button) return;
    const all = button.parentElement.classList.contains("cut");
    showAll(button.parentElement, all);
    // It has gone up with the end of the text.
    if (!all) button.scrollIntoView({ block: "nearest" });
  });
  document.addEventListener("focusin", (e) => {
    const box = e.target.closest(".read-more.cut > div");
    if (!box) return;
    // The last line can hardly be seen.
    const end = box.getBoundingClientRect().bottom - parseFloat(getComputedStyle(box).lineHeight);
    if (!box.scrollTop && e.target.getBoundingClientRect().bottom <= end) return;
    showAll(box.parentElement, true);
    e.target.scrollIntoView({ block: "nearest" });
  });
  // The browser found a text there, or followed a link to it.
  document.addEventListener("scroll", (e) => {
    if (e.target.scrollTop && e.target.parentElement?.matches(".read-more.cut")) showAll(e.target.parentElement, true);
  }, true);

  // EditableTable. What was typed and couldn't be saved arrives in the fields, with what is
  // saved next to it. That becomes the default, so that it still counts as a change to save.
  const restoreSaved = (field) => {
    const { value: typed, dataset: { saved } } = field;
    if (saved === undefined) return;
    if (field.matches("select")) for (const option of field.options) option.defaultSelected = option.value === saved;
    else field.defaultValue = saved;
    field.value = typed;
    delete field.dataset.saved;
  };
  const markCell = (field) => {
    const cell = field.closest("td");
    const changed = isFieldChanged(field);
    if (changed === cell.hasAttribute("data-changed")) return;
    cell.toggleAttribute("data-changed", changed);
    const { id } = field.closest(".editable").firstElementChild;
    const described = (field.getAttribute("aria-describedby") ?? "").split(" ").filter((other) => other && other !== id);
    if (changed) described.push(id);
    if (described.length) field.setAttribute("aria-describedby", described.join(" "));
    else field.removeAttribute("aria-describedby");
  };
  const countChanges = (table) => {
    const form = table.closest("form");
    if (!form) return;
    const count = form.querySelectorAll(".editable td[data-changed]").length;
    for (const button of form.querySelectorAll("[type=submit]")) {
      button.dataset.text ??= button.textContent;
      const { text } = button.dataset;
      button.textContent = count ? fill(table.dataset.save, { button: text, count }) : text;
    }
  };
  document.addEventListener("htmx:load", (e) => {
    for (const table of allIn(e.detail.elt, ".editable")) {
      for (const field of table.querySelectorAll("td :is(input, select)")) {
        restoreSaved(field);
        markCell(field);
      }
      countChanges(table);
    }
  });
  document.addEventListener("input", (e) => {
    if (!e.target.matches(".editable td :is(input, select)")) return;
    markCell(e.target);
    countChanges(e.target.closest(".editable"));
  });
  // Rows without changes aren't sent.
  document.addEventListener("htmx:configRequest", (e) => {
    if (!e.target.matches?.("form")) return;
    for (const row of e.target.querySelectorAll(".editable tbody tr:not(:has(> [data-changed]))")) {
      for (const { name } of row.querySelectorAll("[name]")) e.detail.formData.delete(name);
    }
  });
  // To the same column of another row. In the first and last ones, Enter doesn't send the form either.
  document.addEventListener("keydown", (e) => {
    const field = e.target;
    if (!field.matches?.(".editable td :is(input, select)")) return;
    if (e.isComposing || e.ctrlKey || e.altKey || e.metaKey) return;
    const enter = e.key === "Enter";
    const step = enter ? (e.shiftKey ? -1 : 1) : !e.shiftKey && { ArrowDown: 1, ArrowUp: -1 }[e.key];
    if (!step) return;
    // There, the arrows choose, and so does Enter while it is open.
    const isOpen = () => CSS.supports("selector(:open)") && field.matches(":open");
    if (field.matches("select") && (!enter || isOpen())) return;
    e.preventDefault();
    const cell = field.closest("td");
    const row = step > 0 ? cell.parentElement.nextElementSibling : cell.parentElement.previousElementSibling;
    const next = row?.cells[cell.cellIndex].querySelector("input, select");
    next?.focus();
    next?.select?.();
  });

  // Facets. Their form sends them at once: with a delay, the response to the one before could
  // arrive meanwhile and undo the last one.
  document.addEventListener("change", (e) => {
    if (e.target.matches(".facets [type=checkbox]")) e.target.form?.requestSubmit();
  });
  // They arrive again with the list: what was open stays open, and htmx can't give the focus
  // back to something that is still closed.
  let facetsBefore = { open: [] };
  document.addEventListener("htmx:beforeSwap", (e) => {
    const open = [...e.detail.target.querySelectorAll(".facets details[open]")].map((details) => details.id);
    const focused = document.activeElement?.closest(".facets") && document.activeElement.id;
    facetsBefore = { open, focused };
  });
  document.addEventListener("htmx:afterSwap", (e) => {
    for (const details of e.target.querySelectorAll(".facets details")) {
      if (facetsBefore.open.includes(details.id)) details.open = true;
    }
    if (!facetsBefore.focused || document.activeElement !== document.body) return;
    document.getElementById(facetsBefore.focused)?.focus({ preventScroll: true });
  });

  // TreeTable. Each button keeps whether it is open, even inside a closed one: that way,
  // opening that one again brings back what was open.
  const showRows = (table) => {
    let closed = Infinity;
    for (const row of table.querySelectorAll("tbody > [data-depth]")) {
      const depth = Number(row.dataset.depth);
      row.hidden = depth > closed;
      if (row.hidden) continue;
      closed = row.querySelector("th [aria-expanded=false]") ? depth : Infinity;
    }
  };
  const closeRows = (elt) => allIn(elt, ".tree-table").forEach((table) => {
    for (const button of table.querySelectorAll("[data-closed]")) {
      button.setAttribute("aria-expanded", "false");
      delete button.dataset.closed;
    }
    showRows(table);
  });
  // Now and right after each swap, before it is drawn.
  closeRows(document.body);
  document.addEventListener("htmx:afterSwap", (e) => closeRows(e.target));
  document.addEventListener("htmx:load", (e) => closeRows(e.detail.elt));
  document.addEventListener("click", (e) => {
    const button = e.target.closest(".tree-table th [aria-expanded]");
    if (!button) return;
    button.setAttribute("aria-expanded", button.getAttribute("aria-expanded") !== "true");
    showRows(button.closest(".tree-table"));
  });

  // Carousel. The browser moves it, whatever the way; this is for the buttons, and says where it is.
  const slideAt = (list) => {
    const distances = [...list.children].map((slide) => Math.abs(slide.offsetLeft - list.children[0].offsetLeft - list.scrollLeft));
    return distances.indexOf(Math.min(...distances));
  };
  // Where each one is going, until it stops: pressing twice moves two.
  const turning = new WeakMap();
  const describeSlides = (list) => {
    const bar = list.parentElement.querySelector(":scope > .row");
    if (!bar) return;
    const at = turning.get(list)?.at ?? slideAt(list);
    const [previous, position, next] = bar.children;
    const text = fill(position.dataset.text, { number: at + 1, total: list.children.length });
    // Only when it changes, since it is read aloud.
    if (position.textContent !== text) position.textContent = text;
    previous.setAttribute("aria-disabled", at === 0);
    next.setAttribute("aria-disabled", at === list.children.length - 1);
  };
  const waitForSlides = (list, at) => {
    clearTimeout(turning.get(list)?.timer);
    const timer = setTimeout(() => {
      turning.delete(list);
      describeSlides(list);
    }, 150);
    turning.set(list, { at, timer });
    describeSlides(list);
  };
  const showSlide = (list, at) => {
    list.scrollTo({ left: list.children[at].offsetLeft - list.children[0].offsetLeft });
    waitForSlides(list, at);
  };
  document.addEventListener("scroll", (e) => {
    if (e.target.matches?.(".carousel > .slides")) waitForSlides(e.target, turning.get(e.target)?.at);
  }, true);
  document.addEventListener("click", (e) => {
    const button = e.target.closest(".carousel [data-turn]");
    if (!button || button.getAttribute("aria-disabled") === "true") return;
    const list = button.closest(".carousel").querySelector(".slides");
    showSlide(list, (turning.get(list)?.at ?? slideAt(list)) + Number(button.dataset.turn));
  });
  // The browser may bring only a part of the slide into view, and then go back to the one before.
  document.addEventListener("focusin", (e) => {
    const slide = e.target.closest(".carousel > .slides > li");
    if (!slide) return;
    const list = slide.parentElement;
    const at = [...list.children].indexOf(slide);
    // Afterwards, since it may do it after this event.
    requestAnimationFrame(() => list.children[at] === slide && showSlide(list, at));
  });

  // BeforeAfter
  const placeDivider = (range) => range.parentElement.style.setProperty("--at", `${range.value}%`);
  document.addEventListener("input", (e) => {
    if (!e.target.matches(".before-after > input")) return;
    placeDivider(e.target);
    // Looking isn't a change to save.
    e.target.defaultValue = e.target.value;
  });
  // Also when going back to a page.
  document.addEventListener("htmx:load", (e) => {
    allIn(e.detail.elt, ".before-after > input").forEach(placeDivider);
    allIn(e.detail.elt, ".carousel > .slides").forEach(describeSlides);
  });

  // PrintSheet. Only from its button does the rest of the page stay out.
  document.addEventListener("click", (e) => {
    const sheet = e.target.closest(".print-now")?.closest(".print-sheet");
    if (!sheet) return;
    if (!sheet.classList.contains("only-printed")) {
      sheet.classList.add("only-printed");
      addEventListener("afterprint", () => sheet.classList.remove("only-printed"), { once: true });
    }
    print();
  });

  // TodoList. Each request only changes its own task, and ticks nothing at all, so what is
  // pressed meanwhile isn't lost: htmx sends the last state once the one before has arrived.
  const countTasks = (todo) => {
    const boxes = [...todo.querySelectorAll(".todo-item [type=checkbox]")];
    const count = boxes.filter((box) => !box.checked).length;
    const status = todo.querySelector("[role=status]");
    const { left, done, empty } = status.dataset;
    const text = !boxes.length ? empty : count ? fill(left, { count }) : done;
    if (status.textContent !== text) status.textContent = text;
  };
  document.addEventListener("change", (e) => {
    if (e.target.matches(".todo-item [type=checkbox]")) countTasks(e.target.closest(".todo"));
  });
  let removedAt = -Infinity;
  document.addEventListener("htmx:beforeSwap", (e) => {
    const { xhr, target, requestConfig: { elt, formData } } = e.detail;
    // What isn't right is only shown for a new task. Here, htmx would do as if it had worked.
    if (xhr.status >= 400 && elt.matches(".votes, .todo-item *")) {
      e.detail.shouldSwap = false;
      e.detail.isError = true;
    } else if (xhr.status >= 400 && elt.matches(".todo-add") && e.detail.shouldSwap) {
      e.detail.target = elt.querySelector(".error");
      e.detail.swapOverride = "innerHTML";
      elt.querySelector("input").setAttribute("aria-invalid", "true");
    } else if (elt.matches(".todo-item .button")) {
      // Also with a 204.
      e.detail.shouldSwap = true;
      removedAt = performance.now();
      if (!target.contains(document.activeElement)) return;
      const next = target.nextElementSibling ?? target.previousElementSibling;
      (next ?? target.closest(".todo").querySelector(".todo-add")).querySelector("input").focus();
    } else if (elt.matches(".votes")) {
      // VoteButtons: something else was chosen meanwhile, and its own answer will come.
      elt.dataset.saved = formData.get("vote");
      if (elt.dataset.vote !== elt.dataset.saved) e.detail.shouldSwap = false;
    }
  });
  // The second click of a double one falls on the task that has taken its place.
  document.addEventListener("click", (e) => {
    if (performance.now() - removedAt < 500 && e.target.closest?.(".todo-item .button")) e.stopPropagation();
  }, true);
  document.addEventListener("htmx:afterRequest", (e) => {
    const { target: elt, detail: { xhr, successful, requestConfig: { formData } } } = e;
    if (elt.matches?.(".todo-item [type=checkbox]")) {
      // The default is what the server has.
      if (successful) elt.defaultChecked = formData.has("done");
      else elt.checked = elt.defaultChecked;
    } else if (elt.matches?.(".todo-add") && successful && xhr.status < 400) {
      const input = elt.querySelector("input");
      // Unless the next one is already being typed.
      if (input.value === formData.get("text")) input.value = "";
      input.removeAttribute("aria-invalid");
      elt.querySelector(".error").textContent = "";
      if (elt.contains(document.activeElement)) input.focus();
    }
    // After deleting one, this comes from its list.
    const todo = elt.closest?.(".todo");
    if (todo) countTasks(todo);
  });

  // FaqList. By words, in any order.
  const findQuestions = (faq) => {
    const words = plain(faq.querySelector(":scope > [type=search]").value).split(/\s+/);
    let count = 0;
    for (const question of faq.querySelectorAll(":scope > details")) {
      const text = plain(`${question.querySelector("summary").textContent} ${question.querySelector(".answer").textContent}`);
      question.hidden = !words.every((word) => text.includes(word));
      if (!question.hidden) count++;
    }
    const status = faq.querySelector(":scope > [role=status]");
    const text = count ? fill(status.dataset.count, { count }) : status.dataset.none;
    if (status.textContent !== text) status.textContent = text;
  };
  document.addEventListener("input", (e) => {
    if (e.target.matches(".faq > [type=search]")) findQuestions(e.target.parentElement);
  });
  // The one in the address.
  const openQuestion = (arrived) => {
    if (location.hash.length < 2) return;
    let question;
    try {
      question = document.getElementById(decodeURIComponent(location.hash.slice(1)));
    } catch {}
    if (!question?.matches(".faq > details") || !arrived.contains(question)) return;
    if (question.hidden) {
      const faq = question.parentElement;
      faq.querySelector(":scope > [type=search]").value = "";
      findQuestions(faq);
    }
    question.open = true;
    question.scrollIntoView();
  };
  document.addEventListener("htmx:load", (e) => openQuestion(e.detail.elt));
  addEventListener("hashchange", () => openQuestion(document));

  // VoteButtons. `data-vote` is what is shown, and `data-saved` what the server has.
  const showVote = (votes, vote) => {
    votes.dataset.vote = vote;
    for (const button of votes.querySelectorAll("button")) {
      const pressed = button.value === vote;
      button.setAttribute("aria-pressed", pressed);
      button.querySelector(".count").textContent = Number(button.dataset.others) + (pressed ? 1 : 0);
    }
  };
  let lastVote = { at: -Infinity };
  document.addEventListener("click", (e) => {
    const button = e.target.closest(".votes button");
    if (!button) return;
    // The second click of a double one would take it back.
    const now = performance.now();
    if (button.id === lastVote.id && now - lastVote.at < 500) return;
    lastVote = { id: button.id, at: now };
    const votes = button.closest(".votes");
    showVote(votes, button.value === votes.dataset.vote ? "" : button.value);
    htmx.trigger(votes, "vote");
  });
  // Read as it is sent: one that was waiting takes the last choice.
  document.addEventListener("htmx:configRequest", (e) => {
    if (e.target.matches?.(".votes")) e.detail.formData.set("vote", e.target.dataset.vote);
  });
  document.addEventListener("htmx:afterRequest", (e) => {
    const { target: votes, detail: { successful, requestConfig } } = e;
    if (successful || !votes.matches?.(".votes")) return;
    if (votes.dataset.vote === requestConfig.formData.get("vote")) showVote(votes, votes.dataset.saved);
  });

  // MaskedField. A mask says what fits in it, how it looks and where each character goes. In a
  // pattern, "#" is a digit and "@" a letter: typing.rs reads it in the same way.
  const lettersAndDigits = (text) => [...text].filter((char) => /[\p{L}\p{N}]/u.test(char));
  const patternMask = (pattern) => {
    const isMark = (char) => char === "#" || char === "@";
    const fits = (mark, char) => (mark === "#" ? /^[0-9]$/ : /^[a-z]$/i).test(char);
    const isSame = (one, other) => one.toLowerCase() === other?.toLowerCase();
    const form = [...pattern].filter((char) => isMark(char) || lettersAndDigits(char).length);
    const marks = form.filter(isMark);
    const lead = pattern.slice(0, Math.max(pattern.search(/[#@]/), 0));
    const fixed = lettersAndDigits(lead);
    // Such as a "+", which can only be the start of what goes before.
    const startsAsPattern = (text) => lead && isSame(text.slice(0, 1), lead[0]) && !fits(marks[0], text[0]);
    const fit = (chars) => {
      const fitting = [];
      for (const char of chars) if (fitting.length < marks.length && fits(marks[fitting.length], char)) fitting.push(char);
      return fitting;
    };
    // Complete, and with what is fixed: all of it, or only the end of what goes before.
    const complete = (chars) => {
      for (let from = 0; from <= fixed.length; from++) {
        const whole = form.slice(from);
        if (whole.length !== chars.length) continue;
        if (whole.every((mark, i) => (isMark(mark) ? fits(mark, chars[i]) : isSame(mark, chars[i])))) {
          return chars.filter((_, i) => isMark(whole[i]));
        }
      }
    };
    return {
      size: marks.length,
      fit,
      read: (chars) => complete(chars) ?? fit(chars),
      readAll: (text) => {
        const chars = lettersAndDigits(text);
        let from = 0;
        if (startsAsPattern(text)) while (from < fixed.length && isSame(fixed[from], chars[from])) from++;
        return complete(chars) ?? fit(chars.slice(from));
      },
      isStart: (text) => {
        const [start, whole] = [text, lead].map((part) => part.replace(/\s/g, "").toLowerCase());
        return Boolean(startsAsPattern(text)) && whole.startsWith(start);
      },
      show: (chars) => {
        const places = [];
        let text = "";
        if (!chars.length) return { text, places };
        for (const char of pattern) {
          // A separator only appears with what goes after it, or it couldn't be deleted.
          if (places.length === chars.length && chars.length < marks.length) break;
          if (isMark(char)) places.push(text.length);
          text += isMark(char) ? chars[places.length - 1] : char;
        }
        return { text, places };
      },
    };
  };
  const rutMask = (() => {
    const fit = (chars) => {
      const fitting = [];
      for (const char of chars) {
        if (fitting.length === 9 || fitting.at(-1) === "K") break;
        if (/^[0-9]$/.test(char)) fitting.push(char);
        else if (/^k$/i.test(char) && fitting.length) fitting.push("K");
      }
      return fitting;
    };
    return {
      size: 9,
      fit,
      read: fit,
      readAll: (text) => fit(lettersAndDigits(text)),
      isStart: () => false,
      show: (chars) => {
        const places = [];
        let text = "";
        chars.forEach((char, i) => {
          const after = chars.length - 1 - i;
          if (i && !after) text += "-";
          else if (i && after % 3 === 0) text += ".";
          places.push(text.length);
          text += char;
        });
        return { text, places };
      },
    };
  })();
  const maskOf = ({ dataset }) => (dataset.pattern === undefined ? rutMask : patternMask(dataset.pattern));
  // What each field had before the change, and where in it is what was typed.
  const masked = new WeakMap();
  const rememberMasked = (input, value) => {
    const mask = maskOf(input);
    const shown = mask.show(mask.readAll(value));
    const all = () => (mask.isStart(value) ? [] : [...value.matchAll(/[\p{L}\p{N}]/gu)].map(({ index }) => index));
    const before = { value, places: shown.text === value ? shown.places : all() };
    masked.set(input, before);
    return before;
  };
  document.addEventListener("focusin", (e) => {
    if (e.target.matches(".masked") && masked.get(e.target)?.value !== e.target.value) rememberMasked(e.target, e.target.value);
  });
  const editMasked = (e) => {
    const input = e.target;
    // Otherwise, the keyboards that compose words would write them twice.
    if (!input.matches?.(".masked") || e.isComposing) return;
    const mask = maskOf(input);
    const { value: text } = input;
    const before = masked.get(input) ?? rememberMasked(input, input.defaultValue);
    if (text === before.value) return;
    // The cursor is where the change ends: what goes after it was already there.
    const cursor = before.value.endsWith(text.slice(input.selectionEnd)) ? input.selectionEnd : text.length;
    const rest = text.slice(cursor);
    const end = before.value.length - rest.length;
    let start = 0;
    while (start < Math.min(cursor, end) && before.value[start] === text[start]) start++;
    const charsAt = (isThere) => before.places.filter(isThere).map((place) => before.value[place]);
    const head = charsAt((place) => place < start);
    const tail = charsAt((place) => place >= end);
    const added = lettersAndDigits(text.slice(start, cursor));
    const isDeleting = Boolean(e.inputType?.startsWith("delete"));

    let chars;
    if (tail.length) chars = mask.fit([...head, ...added]).slice(0, Math.max(mask.size - tail.length, 0));
    else if (head.length) chars = mask.read([...head, ...added]);
    else if (mask.isStart(text) && !isDeleting) return void masked.set(input, { value: text, places: [] });
    else chars = mask.readAll(text);

    const join = (first) => {
      const all = mask.fit([...first, ...tail]);
      return all.length === first.length + tail.length ? all : null;
    };
    let all = join(chars);
    // What was added would leave out something that was already there.
    if (!all && join(head)) all = join(chars = head);
    let shown, position;
    if (all) {
      shown = mask.show(all);
      const { places } = shown;
      position = chars.length ? places[chars.length - 1] + 1 : places[0] ?? 0;
      // Delete stops before a separator, and would never get past it.
      if (e.inputType === "deleteContentForward" && shown.text === before.value) position = places[chars.length] ?? position;
    } else {
      // Without a letter in the middle, the digits after it have nowhere to go: they wait.
      const { text: first, places } = mask.show(chars);
      const moved = before.places.filter((place) => place >= end).map((place) => place - end + first.length);
      shown = { text: first + rest, places: [...places, ...moved] };
      position = first.length;
    }
    masked.set(input, { value: shown.text, places: shown.places });
    if (text !== shown.text) input.value = shown.text;
    if (document.activeElement === input) input.setSelectionRange(position, position);
  };
  // Before the form finds out, in case it is sent with each change.
  for (const type of ["input", "compositionend"]) document.addEventListener(type, editMasked, true);

  // TagsField. What isn't a tag yet stays in the text, which is sent too.
  const tagsIn = (text) => text.split(/[,\r\n]/).map((tag) => tag.trim()).filter(Boolean);
  // Returns the ones that don't fit.
  const addTags = (field, tags, max = Number(field.dataset.max ?? Infinity)) => {
    const list = field.querySelector(".chosen");
    const seen = new Set([...list.querySelectorAll("input")].map(({ value }) => value.toLowerCase()));
    const left = [];
    let message = "";
    for (const tag of tags) {
      if (seen.has(tag.toLowerCase())) message ||= fill(field.dataset.repeated, { tag });
      else if (seen.size >= max) left.push(tag);
      else {
        seen.add(tag.toLowerCase());
        addChosen(list, tag, tag);
      }
    }
    if (left.length) message = fill(field.dataset.full, { max });
    if (message) announce(field, message);
    else field.querySelector("[role=status]").textContent = "";
    return left;
  };
  const openTags = (elt) => {
    for (const field of allIn(elt, ".tags")) {
      const input = field.querySelector(".tag-text");
      const { value, defaultValue: sent } = input;
      if (!sent) continue;
      // Also what the server sent, so that it doesn't count as a change to save.
      input.defaultValue = "";
      input.value = value === sent ? "" : value;
      addTags(field, tagsIn(sent), Infinity);
      delete field.querySelector(".chosen").dataset.changed;
    }
  };
  // Now and right after each swap, before it is drawn.
  openTags(document.body);
  document.addEventListener("htmx:afterSwap", (e) => openTags(e.target));
  document.addEventListener("htmx:load", (e) => openTags(e.detail.elt));
  const addTyped = (input) => {
    input.value = addTags(input.closest(".tags"), tagsIn(input.value)).join(", ");
  };
  // How this left each text. Some browsers tell twice about the same change, and the second time
  // would delete what the first one said.
  const leftTags = new WeakMap();
  const editTags = (e) => {
    const input = e.target;
    if (!input.matches?.(".tag-text") || e.isComposing || leftTags.get(input) === input.value) return;
    splitTags(input, e);
    leftTags.set(input, input.value);
  };
  const splitTags = (input, e) => {
    const { value } = input;
    // Chosen among the suggestions. The correction of a word looks the same.
    const isPicked = e.type === "input" && (!e.inputType || e.inputType === "insertReplacementText");
    if (isPicked && [...(input.list?.options ?? [])].some((option) => option.value === value)) return addTyped(input);
    if (!value.includes(",")) return void (input.closest(".tags").querySelector("[role=status]").textContent = "");
    const after = value.length - input.selectionEnd;
    const typed = value.slice(value.lastIndexOf(",") + 1).trimStart();
    const left = addTags(input.closest(".tags"), tagsIn(value.slice(0, value.lastIndexOf(","))));
    input.value = [...left, typed].filter(Boolean).join(", ");
    const cursor = Math.max(input.value.length - after, 0);
    input.setSelectionRange(cursor, cursor);
  };
  for (const type of ["input", "compositionend"]) document.addEventListener(type, editTags, true);
  document.addEventListener("paste", (e) => {
    const input = e.target;
    const text = e.clipboardData?.getData("text/plain");
    // The browser would join the lines.
    if (!input.matches?.(".tag-text") || !/[,\r\n]/.test(text ?? "")) return;
    e.preventDefault();
    input.setRangeText(text.replace(/[\r\n]+/g, ","), input.selectionStart, input.selectionEnd, "end");
    addTyped(input);
  });
  document.addEventListener("keydown", (e) => {
    if (e.isComposing) return;
    if (e.target.matches?.(".tag-text")) {
      if (e.key === "Enter") {
        // Never the form: it would be sent by pressing it once too many.
        e.preventDefault();
        addTyped(e.target);
      } else if (e.key === "Backspace" && !e.target.value && !e.repeat) {
        e.target.closest(".tags").querySelector(".chosen li:last-child button")?.focus();
        e.preventDefault();
      }
    } else if (e.target.matches?.(".tags .chosen button") && ["Backspace", "Delete"].includes(e.key)) {
      e.preventDefault();
      if (!e.repeat) e.target.click();
    }
  });
  // Before it is removed: there may be room for one more now.
  document.addEventListener("click", (e) => {
    const field = e.target.closest(".chosen button")?.closest(".tags");
    if (field) field.querySelector("[role=status]").textContent = "";
  }, true);

  // SignatureField. The ink is always dark and the paper white, also in what is sent.
  const cleanPad = (canvas) => {
    const context = canvas.getContext("2d");
    context.fillStyle = "#fff";
    context.fillRect(0, 0, canvas.width, canvas.height);
    return context;
  };
  const openPads = new WeakSet();
  document.addEventListener("htmx:load", (e) => {
    for (const canvas of allIn(e.detail.elt, ".signature-pad canvas")) {
      if (openPads.has(canvas)) continue;
      openPads.add(canvas);
      const context = cleanPad(canvas);
      const { value } = canvas.previousElementSibling;
      if (!value) continue;
      const image = new Image();
      image.onload = () => context.drawImage(image, 0, 0, canvas.width, canvas.height);
      image.src = value;
    }
  });
  const saveSignature = (canvas) => {
    const field = canvas.closest(".signature");
    const { max, tooLarge } = field.dataset;
    const url = canvas.toDataURL("image/png");
    // Each 4 characters are 3 bytes.
    const isTooLarge = (url.length - url.indexOf(",") - 1) * 3 / 4 > Number(max);
    canvas.previousElementSibling.value = isTooLarge ? "" : url;
    const status = field.querySelector("[role=status]");
    if (isTooLarge && !status.textContent) status.textContent = tooLarge;
    field.dataset.changed = "";
  };
  let stroke;
  const drawTo = ({ clientX, clientY }) => {
    const { canvas, context, x, y } = stroke;
    const { left, top, width } = canvas.getBoundingClientRect();
    const scale = canvas.width / width;
    stroke.x = (clientX - left) * scale;
    stroke.y = (clientY - top) * scale;
    // As thick on any screen.
    Object.assign(context, { strokeStyle: "#14213d", lineWidth: 2.5 * scale, lineCap: "round" });
    context.beginPath();
    // A line without any length isn't drawn, and a dot is one.
    context.moveTo(x ?? stroke.x + 0.1, y ?? stroke.y);
    context.lineTo(stroke.x, stroke.y);
    context.stroke();
  };
  document.addEventListener("pointerdown", (e) => {
    // Neither the other buttons nor the palm of the hand.
    if (!e.target.matches?.(".signature-pad canvas") || e.button !== 0 || !e.isPrimary) return;
    e.target.setPointerCapture(e.pointerId);
    stroke = { canvas: e.target, context: e.target.getContext("2d"), pointer: e.pointerId };
    drawTo(e);
  });
  document.addEventListener("pointermove", (e) => {
    if (stroke?.pointer !== e.pointerId) return;
    // All the points since the last frame, for a smooth line.
    const points = e.getCoalescedEvents?.() ?? [];
    (points.length ? points : [e]).forEach(drawTo);
  });
  for (const type of ["pointerup", "pointercancel"]) {
    document.addEventListener(type, (e) => {
      if (stroke?.pointer !== e.pointerId) return;
      saveSignature(stroke.canvas);
      stroke = undefined;
    });
  }
  document.addEventListener("click", (e) => {
    const field = e.target.closest(".clear-signature")?.closest(".signature");
    if (!field) return;
    const canvas = field.querySelector("canvas");
    cleanPad(canvas);
    canvas.previousElementSibling.value = "";
    field.querySelector("[role=status]").textContent = "";
    field.dataset.changed = "";
  });

  // ActiveFilters: the form does the rest.
  document.addEventListener("click", (e) => {
    const button = e.target.closest("[data-clear]");
    const form = button && document.querySelector(button.closest("[data-form]").dataset.form);
    if (!form) return;
    const { clear, value } = button.dataset;
    const names = clear.split(" ");
    for (const field of form.elements) {
      if (!names.includes(field.name)) continue;
      // Facets: only the one with that value or, to clear all, every one.
      if (!field.matches("[type=checkbox]")) field.value = "";
      else if (value === undefined || field.value === value) field.checked = false;
    }
    form.dispatchEvent(new Event("input", { bubbles: true }));
  });

  document.addEventListener("click", (e) => {
    const value = e.target.closest(".inline-edit > .value");
    if (value) editInline(value.parentElement, true);
    const step = e.target.closest("[data-step]");
    if (step) {
      const input = step.parentElement.querySelector("input");
      if (step.dataset.step > 0) input.stepUp();
      else input.stepDown();
      input.dispatchEvent(new Event("input", { bubbles: true }));
      input.dispatchEvent(new Event("change", { bubbles: true }));
    }
    const revealing = e.target.closest("[data-reveal]");
    if (revealing) reveal(revealing, revealing.previousElementSibling.type === "password");
    const closing = e.target.closest("[data-close-modal]")?.closest("dialog");
    if (closing) closeModal(closing);
    e.target.closest(".menu:not(.bell-panel) .button")?.closest(".menu").hidePopover();
    const openMenu = e.target.closest(".open-menu");
    if (openMenu) openMenu.setAttribute("aria-expanded", openMenu.getAttribute("aria-expanded") !== "true");
    if (e.target.closest(".theme")) {
      const system = matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
      const { dataset } = document.documentElement;
      const next = (dataset.theme ?? system) === "dark" ? "light" : "dark";
      // The same as the system: it goes back to following it.
      if (next === system) delete dataset.theme;
      else dataset.theme = next;
      try {
        if (next === system) localStorage.removeItem("zingy-theme");
        else localStorage.setItem("zingy-theme", next);
      } catch {}
    }
    const copied = e.target.closest("[data-copied]");
    if (copied) copy(copied);
    const option = e.target.closest(".options [data-value]");
    if (option) choose(option.closest(".autocomplete").querySelector("[role=combobox]"), option);
    const tab = e.target.closest("[role=tab]");
    if (tab) selectTab(tab);
  });

  // Sending a file only to have it rejected can take minutes.
  document.addEventListener("change", (e) => {
    const { maxSize, tooLarge } = e.target.dataset;
    if (!maxSize || !(e.target.files?.[0]?.size > Number(maxSize))) return;
    e.target.value = "";
    showToast("danger", tooLarge);
  });

  document.addEventListener("keydown", (e) => {
    const tab = e.target.closest?.("[role=tab]");
    const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key];
    if (!tab || !step) return;
    const tabs = [...tab.parentElement.children];
    const next = tabs[(tabs.indexOf(tab) + step + tabs.length) % tabs.length];
    selectTab(next);
    next.focus();
  });

  // What other people change. While the tab is hidden it doesn't listen, and on its return the
  // server says when each thing last changed.
  const liveUrl = document.querySelector("meta[name=zingy-live]")?.content;
  if (liveUrl) {
    let source, seen, timer;
    const own = new Map();
    const pending = new Map();
    // Reloading now would lose what is being typed, chosen, asked or sent.
    const isBusy = () => isChanged(document.querySelector("main")) ||
      document.querySelector(".selection:not([hidden]), .menu:popover-open:not(.bell-panel), .inline-edit > div:not([hidden]), dialog[open], .sortable .dragging, .htmx-request");
    const reload = () => {
      timer = undefined;
      if (!pending.size) return;
      if (isBusy()) return void (timer = setTimeout(reload, 2000));
      for (const [name, number] of pending) {
        // This same page did it, and nobody else since then.
        if (own.get(name) !== number) document.body.dispatchEvent(new CustomEvent(name, { bubbles: true }));
      }
      pending.clear();
    };
    const listen = () => {
      if (document.hidden) return source?.close();
      if (source && source.readyState !== EventSource.CLOSED) return;
      source = new EventSource(liveUrl);
      // The browser tries again by itself, except after an answer such as the 502 of a proxy.
      source.onerror = (e) => {
        if (e.target.readyState === EventSource.CLOSED) setTimeout(listen, 60000);
      };
      source.onmessage = (e) => {
        const now = JSON.parse(e.data);
        for (const name in now) if (seen && seen[name] !== now[name]) pending.set(name, now[name]);
        seen = now;
        // Not everybody at the same time.
        timer ??= setTimeout(reload, 300 + Math.random() * 700);
      };
    };
    document.addEventListener("htmx:beforeOnLoad", (e) => {
      const names = e.detail.xhr.getResponseHeader("zingy-announced");
      for (const event of names?.split(" ") ?? []) {
        const [name, number] = event.split("=");
        own.set(name, Number(number));
      }
    });
    document.addEventListener("visibilitychange", listen);
    listen();
  }

  document.addEventListener("zingy:toast", (e) => showToast(e.detail.tone, e.detail.text));
  const showError = (name) => showToast("danger", document.getElementById("toasts").dataset[name]);
  document.addEventListener("htmx:responseError", (e) =>
    showError({ 403: "forbidden", 404: "missing", 502: "busy", 503: "busy", 504: "busy" }[e.detail.xhr.status] ?? "failed"));
  document.addEventListener("htmx:sendError", () => showError("offline"));
})();
