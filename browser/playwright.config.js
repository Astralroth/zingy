import { defineConfig, devices } from "@playwright/test";

// The one to try: "chromium", "firefox" or "webkit", which is the engine of Safari.
const browser = process.env.BROWSER_NAME || "chromium";
const desktop = { chromium: "Desktop Chrome", firefox: "Desktop Firefox", webkit: "Desktop Safari" }[browser];
// Playwright has no phones with Firefox.
const phone = { chromium: "Pixel 7", webkit: "iPhone 15" }[browser];

// Without HTTPS, Safari doesn't keep the session.
const isSafari = browser === "webkit";
const demo = isSafari ? "https://localhost:3050" : "http://localhost:3040";
const accounts = isSafari ? "https://localhost:3052" : "http://localhost:3042";

// An empty value counts as none, and hides the one of a `.env`: these tests never use a real
// database nor a mail server.
const inMemory = { DB_HOST: "", SMTP_HOST: "", LOG_DIR: "", PUBLIC_URL: "", HOST: "127.0.0.1" };
const server = {
  cwd: "..",
  // `npm test` has already built it. Long, for whoever starts Playwright on its own.
  timeout: 15 * 60_000,
  gracefulShutdown: { signal: "SIGTERM", timeout: 2_000 },
};

// With HTTPS, in front of another.
const secure = (port, behind) => ({
  ...server,
  name: `https ${port}`,
  command: `node browser/https.js ${port} ${behind}`,
  url: `https://localhost:${port}/login`,
  ignoreHTTPSErrors: true,
});

const phones = (device) => [
  {
    name: "phone",
    testDir: "phone",
    testIgnore: "demo-*.js",
    fullyParallel: true,
    use: { ...device, baseURL: "http://127.0.0.1:3041" },
  },
  {
    name: "phone, demo",
    testDir: "phone",
    testMatch: "demo-*.js",
    dependencies: ["first account"],
    use: { ...device, baseURL: demo, storageState: "test-results/account.json" },
  },
];

// The pages of `zingy::Accounts` need PostgreSQL, with the same variable as the tests of the data.
const hasPostgres = Boolean(process.env.TEST_PG_PASSWORD);

export default defineConfig({
  testMatch: "*.js",
  // The others are slower, above all looking for problems of access: in the computers of GitHub, each
  // part takes them a minute and a half.
  timeout: browser === "chromium" ? 30_000 : 90_000,
  forbidOnly: Boolean(process.env.CI),
  workers: process.env.CI ? 4 : undefined,
  reporter: process.env.CI ? [["github"], ["list"], ["html", { open: "never" }]] : "list",
  use: {
    ...devices[desktop],
    // What each person sees depends on them.
    locale: "en-US",
    timezoneId: "America/Santiago",
    colorScheme: "light",
    ignoreHTTPSErrors: isSafari,
    trace: process.env.CI ? "retain-on-failure" : "off",
    // For computers where Playwright can't find its own.
    launchOptions: { executablePath: process.env.BROWSER_PATH || undefined },
  },
  projects: [
    {
      name: "site",
      testDir: "site",
      // It keeps nothing, so nothing here can disturb anything else.
      fullyParallel: true,
      use: { baseURL: "http://127.0.0.1:3041" },
    },
    {
      name: "first account",
      testDir: "demo",
      testMatch: "first-account.js",
      use: { baseURL: demo },
    },
    {
      // One server for all: in each file, one test after another, and each one with its own data.
      name: "demo",
      testDir: "demo",
      testIgnore: "first-account.js",
      dependencies: ["first account"],
      use: { baseURL: demo, storageState: "test-results/account.json" },
    },
    {
      // The site as files, the way GitHub Pages serves it.
      name: "exported",
      testDir: "exported",
      fullyParallel: true,
      use: { baseURL: "http://127.0.0.1:3043" },
    },
    ...(phone ? phones(devices[phone]) : []),
    ...(hasPostgres ? [{ name: "accounts", testDir: "accounts", use: { baseURL: accounts } }] : []),
  ],
  webServer: [
    {
      ...server,
      name: "site",
      command: "cargo run --locked -p site",
      url: "http://127.0.0.1:3041",
      env: { PORT: "3041", HOST: "127.0.0.1" },
    },
    {
      ...server,
      name: "exported",
      command: "cargo run --locked -p site -- export target/exported zingy && node browser/serve.js target/exported zingy 3043",
      url: "http://127.0.0.1:3043/zingy/",
    },
    {
      ...server,
      name: "demo",
      command: "cargo run --locked -p demo",
      env: { ...inMemory, PORT: "3040" },
      // Its log has a line for each request.
      stderr: "ignore",
      // The link of the first account arrives in the tests as SETUP_TOKEN.
      wait: { stderr: /setup\?token=(?<setup_token>\w+)[\s\S]*Listening on/ },
    },
    ...(hasPostgres ? [{
      ...server,
      name: "accounts",
      command: "cargo run --locked -p examples --bin accounts-for-browser",
      env: { PORT: "3042" },
      wait: { stdout: /setup\?token=(?<accounts_token>\w+)/ },
    }] : []),
    ...(isSafari ? [secure(3050, 3040), ...(hasPostgres ? [secure(3052, 3042)] : [])] : []),
  ],
});
