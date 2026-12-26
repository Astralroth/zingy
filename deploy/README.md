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
     `target/release/demo`. Rename it to `zingy`. [What it needs](#on-linux) is below.
2. Fill in the settings, based on `.env.example`. In Windows, in the file `.env` next to the
   program; on Linux, in `/etc/zingy.env`, and without `LOG_DIR`:
   - `PUBLIC_URL`, with the final address, such as `https://customers.example.com`.
   - A database that already exists and its own login, never `sa`, `postgres` or `root`. In SQL
     Server, the login needs `db_datareader`, `db_datawriter` and `db_ddladmin` in that database.
     In PostgreSQL, with `DB_ENGINE=postgres`, it is enough to make it the owner:
     `CREATE DATABASE zingy OWNER zingy ENCODING 'UTF8' TEMPLATE template0`. In MySQL, with
     `DB_ENGINE=mysql`, see [below](#mysql).
   - Without `SAMPLE_DATA`, so that there are no made-up customers.
3. Start it on its own: `install-windows.ps1` on Windows, `zingy.service` on Linux. In Windows, the
   program needs a folder of its own, such as `C:\zingy`: only administrators can change it from then on.
4. Set up one proxy, on the same computer:

   | Proxy | Files | Certificate |
   |---|---|---|
   | Caddy | `Caddyfile` | Gets and renews it on its own |
   | nginx | `nginx.conf` | Certbot, for example |
   | IIS | `iis/setup-iis.ps1` and `iis/web.config` | You install and renew it |

   Each file explains its own steps. If you change `PORT`, change it there too.
5. Open the setup link to create the first account. It is in the log: the
   `logs` folder on Windows, `journalctl -u zingy` on Linux.
6. Schedule a backup, and try restoring a copy before you need it: `backup-sqlserver.ps1`,
   `backup-postgres.sh`, whose first lines say how to schedule it, or `mysqldump` in MySQL,
   [as below](#mysql). The copy also has the emails that were waiting then,
   and doesn't know what was sent later: try it without `SMTP_HOST`, or it will send emails and
   reminders again.

## On Linux

Tried on Ubuntu 24.04, with systemd. Other systems change the names of the packages.

To build it, install Rust from [rustup.rs](https://rustup.rs), a C compiler and the headers of
OpenSSL. The server needs none of them, only the same system or a newer one:

```sh
sudo apt install build-essential pkg-config libssl-dev
cargo build --release -p demo
```

The database and its user, in PostgreSQL, on its own computer:

```sh
sudo -u postgres createuser --pwprompt zingy
sudo -u postgres createdb --owner=zingy --encoding=UTF8 --template=template0 zingy
```

If it isn't the computer of Zingy, the connection is always encrypted and its certificate is
checked. So PostgreSQL needs `ssl = on` and a certificate with the name that you write in `DB_HOST`.
If your own authority signed it, copy that one, ending in `.crt`, to
`/usr/local/share/ca-certificates/` in the server of Zingy, and run `sudo update-ca-certificates`.

The program, its settings and the service:

```sh
sudo install -D target/release/demo /opt/zingy/zingy
sudo install -m 600 .env.example /etc/zingy.env
sudo nano /etc/zingy.env
sudo install -m 644 deploy/zingy.service /etc/systemd/system/zingy.service
sudo systemctl daemon-reload
sudo systemctl enable --now zingy
sudo journalctl -u zingy
```

The log must say `Using PostgreSQL` and `Listening on http://127.0.0.1:3000`. If it says
`Using sample data in memory`, `DB_HOST` is missing and nothing is kept. If something is wrong, it
says what and tries again every 5 seconds.

Reminders are sent from 8 to 20 in the time zone of the server, which is often UTC. To use another
one, add it to `/etc/zingy.env`, such as `TZ='America/Santiago'`, and restart Zingy. It needs the
package `tzdata`: without it, the time is still UTC and nothing says so.

### Emails and lost passwords

The program has two commands for whoever manages the server. They need the same settings, which
only the service reads, so start them like this:

```sh
sudo systemd-run --quiet --pipe --wait --collect -p DynamicUser=yes \
  -p EnvironmentFile=/etc/zingy.env /opt/zingy/zingy test-email you@example.com
```

With `reset-password you@example.com` at the end, it writes a link to choose another password. In
Windows, open a terminal as administrator in the folder of the program:
`.\zingy.exe test-email you@example.com`.

## Updating, and going back

A new version updates its tables when it starts, so make a backup first. On Linux, with the new
program already built:

```sh
sudo cp /opt/zingy/zingy /opt/zingy/zingy.before
sudo install target/release/demo /opt/zingy/zingy
sudo systemctl restart zingy
```

The requests in progress finish first, the proxy answers 502 for about a second, and nobody has to
sign in again.

To go back, `sudo mv /opt/zingy/zingy.before /opt/zingy/zingy` and restart it again. The tables stay
as the new version left them. The previous one works with what was only added; if it doesn't,
restore the backup, which loses what was saved since then.

In Windows, as administrator: `Stop-ScheduledTask Zingy`, `Disable-ScheduledTask Zingy`, keep a
copy of `zingy.exe`, replace it and run `install-windows.ps1` again.

## Restoring a backup

In PostgreSQL, on another computer with the same version or a newer one. Create the user and the
database as [above](#on-linux), with the same names, and then:

```sh
sudo -u postgres pg_restore --exit-on-error --single-transaction \
  --dbname=zingy < zingy-20261225-033000.dump
```

It has the accounts, the requests, the attached files and the emails that were waiting. It doesn't
have `/etc/zingy.env`: keep it somewhere safe too. To try the copy, start Zingy there with its own
settings, without `SMTP_HOST`, and sign in with an account of yours.

## Viruses in the files

Without an antivirus, nobody looks at the files that people attach to a request. With ClamAV, one with a
virus isn't kept. It uses more than 1 GB of memory. In Ubuntu:

```sh
sudo apt install clamav-daemon
sudo systemctl status clamav-daemon
```

The first time, it doesn't start until `clamav-freshclam` has downloaded the list of viruses, which
takes some minutes. Then write `CLAMAV='/run/clamav/clamd.ctl'` in the settings and restart Zingy: its log
says `Looking for viruses`. In Windows, or on another computer, `clamd` listens on a port
(`TCPSocket 3310` and `TCPAddr` in `clamd.conf`), and it is `CLAMAV='127.0.0.1:3310'`. That port
has no password and the files travel as they are: only let Zingy reach it.

While ClamAV doesn't answer, no files can be added. The rest goes on working.

## Watching it

The log has a line per request, with the address and the number of the user, and also failed
sign-ins and changes to users.

Watch `/health` with whatever monitoring you use.

With `METRICS_TOKEN` in the settings, `/metrics` says how many requests there are, how long they
take, how many fail and how many connections of the database are in use, for Prometheus. Write there
a random text, such as the one of `openssl rand -hex 32`. In Prometheus, on the same computer:

```yaml
scrape_configs:
  - job_name: zingy
    authorization:
      credentials: the same text
    static_configs:
      - targets: ["127.0.0.1:3000"]
```

Each copy of the application has its own figures: list all of them in `targets`, and not the proxy.

## MySQL

It needs MySQL 8.4. MariaDB doesn't work. The database and its login:

```sql
CREATE DATABASE zingy CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_as_ci;
CREATE USER 'zingy'@'%' IDENTIFIED BY '…';
GRANT SELECT, INSERT, UPDATE, DELETE, CREATE, ALTER, DROP, INDEX, REFERENCES ON zingy.* TO 'zingy'@'%';
```

- `max_allowed_packet` has to be 12 MB or more, for the files of 10 MB. It is 64 MB unless
  someone changed it, and Zingy doesn't start with less.
- From another computer, the certificate of the server has to be valid for the name in `DB_HOST`.
- The time zone and the `sql_mode` of the server don't matter: Zingy sets its own.
- If an update stops because a migration was left half done, the log says how to go on. MySQL
  can't undo a `CREATE` or an `ALTER`, so make a copy before each update.

To make a copy without stopping Zingy, from a computer with the tools of MySQL 8.4:

```sh
mysqldump --host=127.0.0.1 --user=root --password --single-transaction --hex-blob \
  --set-gtid-purged=OFF --result-file=zingy.sql zingy
```

It ends with `Dump completed`: without that line, it isn't whole. To restore it, in a database
that is new and empty:

```sh
mysql --host=127.0.0.1 --user=root --password \
  --execute="CREATE DATABASE zingy_copy CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_as_ci"
mysql --host=127.0.0.1 --user=root --password zingy_copy < zingy.sql
```

Then start Zingy with `DB_NAME=zingy_copy` and look at it. `--single-transaction` is what gives a
copy of one moment while people work. Files take twice their size in the copy, so the server
where you restore it needs a `max_allowed_packet` of 24 MB or more.

## Live updates

Each page on screen keeps a request to `/live` open. It has been tested with two people at once
behind nginx and Caddy, not yet behind IIS. If the changes of other people take minutes to appear,
the proxy is holding them back: `text/event-stream` must not be compressed and, in IIS, the
response buffer threshold of Application Request Routing must be 0. Everything else works the same
without it.

Each of those pages is an open connection. Before having hundreds of people, check the limits:
`LimitNOFILE` in `zingy.service`, and `worker_connections` in `nginx.conf` of nginx, which needs two
for each person.

## Compression

Zingy sends its own scripts and styles compressed. The proxy compresses the pages: the files here
already ask for it, and IIS also needs the feature "Dynamic Content Compression". Without it,
everything works, only larger.

## If it is slow

`busy` in the log means that the database didn't answer in time or that every connection was
in use. The usual cause is a server without enough memory, above all when saving files. To
check it, in SQL Server (PostgreSQL has `pg_stat_activity`, and MySQL `SHOW FULL PROCESSLIST`):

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

- Only open ports 80 and 443. Never the one of the database (1433, 5432 or 3306) or Zingy's (3000).
- Sign-in attempts are limited, every 15 minutes, to 10 per account from one address, 50 per
  account and 100 per address. They are counted in the database, for all the copies together.
- `X-Forwarded-For` is only trusted from a proxy on the same computer. With another proxy or
  a CDN in front of yours, configure yours to trust it (`trusted_proxies` in Caddy,
  `set_real_ip_from` in nginx), or everyone will share the same limit.
- The files here keep password links out of the proxy's access log. Keep it that way if you
  change the log format.
