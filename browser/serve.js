// Serves a folder as GitHub Pages does: inside another folder of the address, a page without its
// ".html", and 404.html for what isn't there. `node serve.js <files> <folder of the address> <port>`
import { readFile } from "node:fs/promises";
import { createServer } from "node:http";
import { extname, join, normalize } from "node:path";

const [root, base, port] = process.argv.slice(2);
const types = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".json": "application/json", ".svg": "image/svg+xml" };

createServer(async (request, response) => {
  const path = normalize(decodeURIComponent(new URL(request.url, "http://localhost").pathname));
  const send = (status, file, content) => {
    response.writeHead(status, { "content-type": `${types[extname(file)] ?? "application/octet-stream"}; charset=utf-8` });
    response.end(content);
  };
  if (path.startsWith(`/${base}/`)) {
    const inside = path.slice(base.length + 2);
    for (const file of [inside, `${inside}.html`, join(inside, "index.html")]) {
      const content = await readFile(join(root, file)).catch(() => null);
      if (content) return send(200, file, content);
    }
  }
  send(404, "404.html", await readFile(join(root, "404.html")));
}).listen(Number(port), "127.0.0.1");
