// The only things the server can't do on its own: modals, menus, toasts, tabs, local
// times and what to do when something doesn't load.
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
  document.addEventListener("htmx:responseError", (e) =>
    showToast("danger", {
      403: "You don't have permission to do that.",
      404: "That item no longer exists.",
    }[e.detail.xhr.status] ?? "The action could not be completed."));
  document.addEventListener("htmx:sendError", () =>
    showToast("danger", "Can't reach the server."));
})();
