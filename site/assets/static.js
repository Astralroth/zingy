// Only in the site as files (see `src/export.rs`): there is no server to answer the examples, so
// this gives back what it answered when the site was exported. The rest is the same htmx.
(() => {
  const base = document.currentScript.src.replace(/\/static\.js.*$/, "");
  const escape = (text) => {
    const span = document.createElement("span");
    span.textContent = text;
    return span.innerHTML.replaceAll('"', "&quot;");
  };
  const inJson = (text) => JSON.stringify(text).slice(1, -1);
  const fill = (text, sent, safe) =>
    text.replace(/\{\{(\w+)\}\}/g, (_, name) => safe(sent.get(name)?.trim() ?? ""));

  // The options that have what was typed, and first the ones that start with it.
  const filter = (html, typed, none) => {
    const q = typed.trim().toLowerCase();
    const joined = q.replaceAll(" ", "");
    const box = document.createElement("template");
    box.innerHTML = html;
    const later = (option) => !option.textContent.toLowerCase().startsWith(joined);
    const found = [...box.content.children]
      .filter(({ textContent }) => [q, joined].some((text) => textContent.toLowerCase().includes(text)))
      .sort((a, b) => later(a) - later(b))
      .slice(0, 10);
    return found.map((option) => option.outerHTML).join("") || none;
  };

  window.XMLHttpRequest = class extends XMLHttpRequest {
    #asked;
    #sent;
    #answer;

    open(method, url) {
      const asked = new URL(url, location.href);
      this.#asked = { key: `${method.toUpperCase()} ${asked.href.slice(base.length).split(/[?#]/)[0]}`, url: asked };
      this.#answer = undefined;
      super.open("GET", `${base}/answers.json`);
    }

    send(body) {
      this.#sent = new URLSearchParams(this.#asked.url.search);
      const fields = body instanceof FormData ? body : new URLSearchParams(body ?? "");
      for (const [name, value] of fields) if (typeof value === "string") this.#sent.append(name, value);
      // The one that shows how something slow arrives later.
      setTimeout(() => super.send(), this.#asked.key === "GET /reports/sales" ? 1000 : 0);
    }

    // Without the file, it is an error like any other.
    #get() {
      if (this.#answer || super.readyState !== 4 || super.status !== 200) return this.#answer;
      const all = JSON.parse(super.responseText);
      const same = ({ when }) =>
        Object.entries(when).every(([name, value]) => (this.#sent.get(name) ?? "").trim() === value);
      const { status, headers, body, none } = all[this.#asked.key]?.find(same) ?? all["GET /nothing"][0];
      const text = none ? filter(body, this.#sent.get("q") ?? "", none) : fill(body, this.#sent, escape);
      const filled = Object.entries(headers).map(([name, value]) => [name, fill(value, this.#sent, inJson)]);
      return (this.#answer = { status, text, headers: Object.fromEntries(filled) });
    }

    get status() {
      return this.#get()?.status ?? super.status;
    }
    get response() {
      return this.#get()?.text ?? super.response;
    }
    get responseText() {
      return this.#get()?.text ?? super.responseText;
    }
    get responseURL() {
      return this.#asked?.url.href ?? "";
    }
    getResponseHeader(name) {
      return this.#get()?.headers[name.toLowerCase()] ?? null;
    }
    getAllResponseHeaders() {
      const headers = Object.entries(this.#get()?.headers ?? {});
      return headers.map(([name, value]) => `${name}: ${value}\r\n`).join("");
    }
  };
})();
