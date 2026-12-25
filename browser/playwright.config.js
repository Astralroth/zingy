import { defineConfig, devices } from "@playwright/test";

// An empty value counts as none, and hides the one of a `.env`: these tests never use a real
// database nor a mail server.
const inMemory = { DB_HOST: "", SMTP_HOST: "", LOG_DIR: "", PUBLIC_URL: "", HOST: "127.0.0.1" };
const server = {
  cwd: "..",
  // `npm test` has already built it. Long, for whoever starts Playwright on its own.
  timeout: 15 * 60_000,
  gracefulShutdown: { signal: "SIGTERM", timeout: 2_000 },
};

// The pages of `zingy::Accounts` need PostgreSQL, with the same variable as the tests of the data.
const hasPostgres = Boolean(process.env.TEST_PG_PASSWORD);

export default defineConfig({
  testMatch: "*.js",
  forbidOnly: Boolean(process.env.CI),
  workers: process.env.CI ? 4 : undefined,
  reporter: process.env.CI ? [["github"], ["list"], ["html", { open: "never" }]] : "list",
  use: {
    ...devices["Desktop Chrome"],
    // What each person sees depends on them.
    locale: "en-US",
    timezoneId: "America/Santiago",
    colorScheme: "light",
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
      use: { baseURL: "http://localhost:3040" },
    },
    {
      // One server for all: in each file, one test after another, and each one with its own data.
      name: "demo",
      testDir: "demo",
      testIgnore: "first-account.js",
      dependencies: ["first account"],
      use: { baseURL: "http://localhost:3040", storageState: "test-results/account.json" },
    },
    ...(hasPostgres ? [{ name: "accounts", testDir: "accounts", use: { baseURL: "http://localhost:3042" } }] : []),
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
  ],
});
