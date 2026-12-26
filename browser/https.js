// Puts HTTPS in front of a server of this computer, with a certificate that only lasts for the
// tests: Safari doesn't keep the cookie of a session without it, not even in localhost.
// `node https.js <port> <port of the server>`
import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { request as ask } from "node:http";
import { createServer } from "node:https";
import { tmpdir } from "node:os";
import { join } from "node:path";

const [port, behind] = process.argv.slice(2).map(Number);
const folder = mkdtempSync(join(tmpdir(), "zingy-"));
const [key, cert] = ["key.pem", "cert.pem"].map((name) => join(folder, name));
execFileSync("openssl", ["req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "2", "-subj", "/CN=localhost",
  "-addext", "subjectAltName=DNS:localhost", "-keyout", key, "-out", cert], { stdio: "ignore" });
const pair = { key: readFileSync(key), cert: readFileSync(cert) };
rmSync(folder, { recursive: true });

createServer(pair, (request, response) => {
  const { method, url: path, headers } = request;
  const onward = ask({ host: "127.0.0.1", port: behind, method, path, headers }, (answer) => {
    response.writeHead(answer.statusCode, answer.rawHeaders);
    // At once, for what stays open waiting for changes.
    response.flushHeaders();
    answer.pipe(response);
  });
  onward.on("error", () => (response.headersSent ? response.destroy() : response.writeHead(502).end()));
  response.on("close", () => onward.destroy());
  request.pipe(onward);
}).listen(port, "127.0.0.1");
