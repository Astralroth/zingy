# Deploying Zingy

The same installation serves an internal network and the internet:

```text
browser ──HTTPS──> Caddy (443) ──> Zingy (127.0.0.1:3000) ──> SQL Server
```

Zingy only listens on its own computer, and Caddy is the only way in. HTTPS is not
optional: without it, browsers don't keep the session.

## Steps

1. Build the program on the same system it will run on: `cargo build --release -p demo`.
   It is `target/release/demo` (`demo.exe` on Windows). Rename it to `zingy`.
2. Put the settings next to it, based on `.env.example`:
   - `PUBLIC_URL`, with the final address, such as `https://customers.example.com`.
   - A database that already exists and its own SQL Server login, never `sa`. The login
     needs `db_datareader`, `db_datawriter` and `db_ddladmin` in that database.
   - Without `SAMPLE_DATA`, so that there are no made-up customers.
3. Start it on its own: `install-windows.ps1` on Windows, `zingy.service` on Linux.
4. Set up Caddy with `Caddyfile`.
5. Open the setup link to create the first account. It is in the log; on Linux, in
   `journalctl -u zingy`.
6. Schedule `backup-sqlserver.ps1`, and try restoring a copy before you need it.

Watch `/health` with whatever monitoring you use.

## On the internet

- Only open ports 80 and 443. Never SQL Server's (1433) or Zingy's (3000).
- Sign-in attempts are limited, every 15 minutes, to 10 per account from one address, 50 per
  account and 100 per address. The count restarts with the application.
- `X-Forwarded-For` is only trusted from a proxy on the same computer. With another proxy or
  a CDN in front of Caddy, configure Caddy's `trusted_proxies`, or everyone will share the
  same limit.
