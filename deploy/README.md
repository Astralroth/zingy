# Deploying Zingy

The same installation serves an internal network and the internet:

```text
browser ──HTTPS──> proxy (443) ──> Zingy (127.0.0.1:3000) ──> SQL Server
```

Zingy only listens on its own computer, and the proxy is the only way in. HTTPS is
not optional: without it, browsers don't keep the session.

## Steps

1. Build the program:
   - Windows: `package.ps1` leaves a `.zip` in `dist/` with everything the server needs.
   - Linux: `cargo build --release -p demo`, on the same system it will run on. It is
     `target/release/demo`. Rename it to `zingy`.
2. Put the settings next to it, based on `.env.example`:
   - `PUBLIC_URL`, with the final address, such as `https://customers.example.com`.
   - A database that already exists and its own SQL Server login, never `sa`. The login
     needs `db_datareader`, `db_datawriter` and `db_ddladmin` in that database.
   - Without `SAMPLE_DATA`, so that there are no made-up customers.
3. Start it on its own: `install-windows.ps1` on Windows, `zingy.service` on Linux.
4. Set up one proxy, on the same computer:

   | Proxy | Files | Certificate |
   |---|---|---|
   | Caddy | `Caddyfile` | Gets and renews it on its own |
   | nginx | `nginx.conf` | Certbot, for example |
   | IIS | `iis/setup-iis.ps1` and `iis/web.config` | You install and renew it |

   Each file explains its own steps. If you change `PORT`, change it there too.
5. Open the setup link to create the first account. It is in the log: the
   `logs` folder on Windows, `journalctl -u zingy` on Linux.
6. Schedule `backup-sqlserver.ps1`, and try restoring a copy before you need it.

The log has a line per request, with the address and the number of the user, and also failed
sign-ins and changes to users.

Watch `/health` with whatever monitoring you use.

## On the internet

- Only open ports 80 and 443. Never SQL Server's (1433) or Zingy's (3000).
- Sign-in attempts are limited, every 15 minutes, to 10 per account from one address, 50 per
  account and 100 per address. The count restarts with the application.
- `X-Forwarded-For` is only trusted from a proxy on the same computer. With another proxy or
  a CDN in front of yours, configure yours to trust it (`trusted_proxies` in Caddy,
  `set_real_ip_from` in nginx), or everyone will share the same limit.
- The files here keep password links out of the proxy's access log. Keep it that way if you
  change the log format.
