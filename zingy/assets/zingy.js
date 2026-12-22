// The only things the server can't do on its own: modals, toasts, tabs and local times.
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
    (dialog.querySelector("[aria-invalid=true]") ??
      dialog.querySelector("input:not([type=hidden]), select, textarea"))?.focus();
  });

  // If what had the focus was replaced, the keyboard goes on from what replaced it
  // instead of going back to the start of the page.
  document.addEventListener("htmx:afterSettle", (e) => {
    const { elt } = e.detail;
    if (document.activeElement !== document.body || !elt.isConnected || !elt.children.length) return;
    elt.dataset.focus = "";
    elt.tabIndex = -1;
    elt.focus({ preventScroll: true });
  });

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
