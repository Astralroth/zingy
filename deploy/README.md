# Deploying Zingy

The same installation serves an internal network and the internet:

```text
browser ──HTTPS──> proxy (443) ──> Zingy (127.0.0.1:3000) ──> database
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
   - A database that already exists and its own login, never `sa` or `postgres`. In SQL Server,
     the login needs `db_datareader`, `db_datawriter` and `db_ddladmin` in that database. In
     PostgreSQL, with `DB_ENGINE=postgres`, it is enough to make it the owner:
     `CREATE DATABASE zingy OWNER zingy ENCODING 'UTF8' TEMPLATE template0`.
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
6. Schedule a backup, and try restoring a copy before you need it: `backup-sqlserver.ps1`, or
   `pg_dump --format=custom` in PostgreSQL. The copy also has the emails that were waiting then,
   and doesn't know what was sent later: try it without `SMTP_HOST`, or it will send emails and
   reminders again.

The log has a line per request, with the address and the number of the user, and also failed
sign-ins and changes to users.

Watch `/health` with whatever monitoring you use.

## Live updates

Each page on screen keeps a request to `/live` open. It hasn't been tested behind a proxy yet.
nginx is told not to hold back what it says, and Caddy shouldn't either. If the changes of other
people take minutes to appear, the proxy is holding them back: with IIS, lower the response
buffer of Application Request Routing. Everything else works the same without it.

## If it is slow

`busy` in the log means that the database didn't answer in time or that every connection was
in use. The usual cause is a server without enough memory, above all when saving files. To
check it, in SQL Server (PostgreSQL has `pg_stat_activity`):

```sql
-- 1 in the first column: Windows is running out of memory.
SELECT process_physical_memory_low, physical_memory_in_use_kb / 1024 AS mb
FROM sys.dm_os_process_memory;
-- SLEEP_BPOOL_STEAL or RESOURCE_SEMAPHORE: waiting for memory. LCK_…: for someone else.
SELECT session_id, wait_type, wait_time, blocking_session_id
FROM sys.dm_exec_requests WHERE session_id > 50;
```

When Windows is short of memory, SQL Server gives its own back until it can hardly work: with
some 250 MB, everything can stop for minutes. Leave at least 2 GB free for it, don't run
several instances on a small computer and, if other programs still take it, reserve some.
It affects every database of that instance:

```sql
EXEC sp_configure 'show advanced options', 1; RECONFIGURE;
EXEC sp_configure 'min server memory (MB)', 1024; RECONFIGURE;
```

## On the internet

- Only open ports 80 and 443. Never the one of the database (1433 or 5432) or Zingy's (3000).
- Sign-in attempts are limited, every 15 minutes, to 10 per account from one address, 50 per
  account and 100 per address. The count restarts with the application.
- `X-Forwarded-For` is only trusted from a proxy on the same computer. With another proxy or
  a CDN in front of yours, configure yours to trust it (`trusted_proxies` in Caddy,
  `set_real_ip_from` in nginx), or everyone will share the same limit.
- The files here keep password links out of the proxy's access log. Keep it that way if you
  change the log format.
