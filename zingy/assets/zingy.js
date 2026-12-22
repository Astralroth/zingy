// The only things the server can't do on its own: modals, menus, confirmations,
// toasts, tabs, theme, autocomplete, copying, local times and retrying what didn't load.
(() => {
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
  };

  const selectTab = (tab) => {
    for (const other of tab.parentElement.children) {
      const active = other === tab;
      other.setAttribute("aria-selected", active);
      other.tabIndex = active ? 0 : -1;
      document.getElementById(other.getAttribute("aria-controls")).hidden = !active;
    }
  };

  document.addEventListener("htmx:afterSwap", (e) => {
    if (e.detail.target.id !== "modal") return;
    const dialog = e.detail.target.querySelector("dialog");
    if (!dialog) return;
    dialog.addEventListener("close", () => dialog.remove());
    dialog.showModal();
    // A group of options can't have the focus itself.
    (dialog.querySelector("fieldset[aria-invalid=true] input, [aria-invalid=true]:not(fieldset)") ??
      dialog.querySelector("input:not([type=hidden]), select, textarea"))?.focus();
  });

  // If what had the focus was replaced, the keyboard goes on from what replaced it
  // instead of going back to the start of the page.
  document.addEventListener("htmx:confirm", (e) => {
    const { question, elt, issueRequest } = e.detail;
    if (!question) return;
    e.preventDefault();
    const dialog = document.getElementById("confirm");
    const pressed = elt.matches("form") ? elt.querySelector("[type=submit]") : elt;
    const danger = pressed?.classList.contains("danger");
    const accept = dialog.querySelector("[value=ok]");
    dialog.querySelector("p").textContent = question;
    accept.textContent = pressed?.textContent || "OK";
    accept.className = `button ${danger ? "danger" : "primary"}`;
    dialog.returnValue = "";
    dialog.onclose = () => {
      if (dialog.returnValue === "ok" && elt.isConnected) issueRequest(true);
    };
    dialog.showModal();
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
  const choose = (input, option) => {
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
    if (!e.target.matches("[role=combobox]")) return;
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

  const hadFocus = new WeakSet();
  document.addEventListener("htmx:beforeSwap", (e) => {
    const { target, xhr } = e.detail;
    if (document.activeElement !== document.body && target.contains(document.activeElement)) hadFocus.add(xhr);
  });
  document.addEventListener("htmx:afterSettle", (e) => {
    const { elt, xhr } = e.detail;
    if (!hadFocus.has(xhr) || document.activeElement !== document.body) return;
    if (!elt.isConnected || !elt.children.length) return;
    elt.dataset.focus = "";
    elt.tabIndex = -1;
    elt.focus({ preventScroll: true });
  });

  // Next to its button, or above if it doesn't fit below.
  document.addEventListener("toggle", (e) => {
    const menu = e.target;
    if (!menu.matches(".menu") || e.newState !== "open") return;
    const button = document.querySelector(`[popovertarget="${CSS.escape(menu.id)}"]`).getBoundingClientRect();
    const { offsetWidth: width, offsetHeight: height } = menu;
    const above = button.bottom + height + 12 > innerHeight && button.top > height + 12;
    menu.style.left = `${Math.max(8, Math.min(button.left, document.documentElement.clientWidth - width - 8))}px`;
    menu.style.top = `${above ? button.top - height - 4 : button.bottom + 4}px`;
  }, true);
  const closeMenus = (e) => {
    for (const menu of document.querySelectorAll(".menu:popover-open")) {
      if (!menu.contains(e.target)) menu.hidePopover();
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

  // Also when the page loads.
  document.addEventListener("htmx:load", (e) => {
    for (const time of e.detail.elt.querySelectorAll("time[datetime]")) {
      // A day is the same in every time zone.
      time.textContent = time.dateTime.includes("T")
        ? new Date(time.dateTime).toLocaleString([], { dateStyle: "medium", timeStyle: "short" })
        : new Date(`${time.dateTime}T00:00`).toLocaleDateString([], { dateStyle: "medium" });
    }
  });

  document.addEventListener("click", (e) => {
    e.target.closest("[data-close-modal]")?.closest("dialog")?.close();
    e.target.closest(".menu .button")?.closest(".menu").hidePopover();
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

  document.addEventListener("zingy:toast", (e) => showToast(e.detail.tone, e.detail.text));
  // It may have been done, only too late to answer.
  const busy = "The server is taking too long. Check whether it was done before trying again.";
  document.addEventListener("htmx:responseError", (e) =>
    showToast("danger", {
      403: "You don't have permission to do that.",
      404: "That item no longer exists.",
      502: busy,
      503: busy,
      504: busy,
    }[e.detail.xhr.status] ?? "The action could not be completed."));
  document.addEventListener("htmx:sendError", () =>
    showToast("danger", "Can't reach the server."));
})();
