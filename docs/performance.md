# How much it can take

How many people an application can attend at once, how long it takes and how much memory it uses,
measured with the demo. The tool is in `load/`, and it isn't part of the published packages.

## Measuring it

On Linux, on a computer that isn't doing anything else, without a browser or a build open:

```sh
ulimit -n 8192
cargo run --release -p load
```

Once it is built, it takes about a minute. It starts the demo with its data in memory, in a free
port of this same computer, measures it and closes it. The results are also left in
`target/load/results.md`. Its first line says the load of the computer before starting. If it is
over 0.5, something else was working: wait and repeat it, because building the program counts too.

The numbers include the work of the tool itself, which takes part of the same processors. A real
server answers more, but its network, its proxy and its database add their own time.

To measure a demo that is already running, with a database for example:

```sh
LOAD_EMAIL=you@example.com LOAD_PASSWORD='...' \
  cargo run --release -p load -- http://127.0.0.1:3000 --pid "$(pgrep -x demo)"
```

With several copies, write all their addresses, and their processes as `--pid 123,124`: the
connections are shared out between them.

Never the one people use: it leaves everybody else waiting, and it adds customers called
"Load test", which it then deletes. It refuses any other computer, unless you add `--elsewhere`.
`--help` shows the rest.

## What it measures

- **Requests**: people who ask again as soon as they have the answer, for 5 seconds. A person
  reading a page asks for something every several seconds, so 50 of these are many more.
- **Signing in**: 40 people at once. Each password is slow to check on purpose. "The page,
  meanwhile" must stay close to "The page, for a few": otherwise, signing in is stopping
  everybody else.
- **Pages open**: people with a list on their screen, who find out on their own of what someone
  else saves. "Everybody knows" is the time since it was sent to be saved until each one hears
  about it. Then each one loads the list again, after waiting between 0.3 and 1 second, as the
  browser does. The last row is repeated: the memory must not grow as much again.
- **Memory** is what the process uses, and **Files**, its open files. Each connection is one.
  After closing the pages, there must be as few as at the beginning.
- **Errors** are answers that aren't a 200, or people who didn't hear about a change.

## Results

On 26 December 2026, with version 0.5.0 before publishing it, in a virtual machine of a cloud with 4 cores (Intel
Xeon at 2.30 GHz) and 15 GB. It was quiet before starting: a load of 0.19 and 0.15. The tool, the
application and the database shared those 4 cores, without a proxy, and the demo has few customers.
Use them to compare one version with the next, not to choose a server.

### One copy, with its data in memory

What Zingy itself takes, without a database:

| Requests | At once | Per second | p50 | p95 | p99 | Errors | Memory | Files |
|---|---|---|---|---|---|---|---|---|
| A script, compressed | 50 | 95209 | 0.5 ms | 0.9 ms | 1.2 ms | 0 | 33.8 MB | 11 |
| A page with a table | 50 | 33058 | 1.5 ms | 2.5 ms | 2.9 ms | 0 | 34.7 MB | 11 |
| A search | 50 | 46142 | 1.1 ms | 1.9 ms | 2.4 ms | 0 | 35.0 MB | 11 |
| The page, for a few | 5 | 20069 | 0.2 ms | 0.5 ms | 0.7 ms | 0 | 35.0 MB | 11 |
| Signing in | 40 | 109 | 388.4 ms | 439.8 ms | 452.7 ms | 0 | 111.7 MB | 12 |
| The page, meanwhile | 5 | 10404 | 0.3 ms | 1.0 ms | 4.6 ms | 0 | 111.7 MB | 12 |

| Pages open | What | p50 | p95 | p99 | Errors | Memory | Files |
|---|---|---|---|---|---|---|---|
| 0 | Before | - | - | - | - | 111.7 MB | 12 |
| 1 | Open | - | - | - | 0 | 111.8 MB | 13 |
| | Saving | 0.3 ms | 0.9 ms | 0.9 ms | 0 | 112.1 MB | 14 |
| | Everybody knows | 0.3 ms | 1.0 ms | 1.0 ms | 0 | 112.1 MB | 14 |
| | Their lists load | 0.7 ms | 1.2 ms | 1.2 ms | 0 | 112.1 MB | 14 |
| 0 | After closing them | - | - | - | - | 112.1 MB | 11 |
| 100 | Open | - | - | - | 0 | 112.9 MB | 211 |
| | Saving | 0.9 ms | 1.1 ms | 1.1 ms | 0 | 114.2 MB | 212 |
| | Everybody knows | 0.8 ms | 1.2 ms | 1.2 ms | 0 | 114.2 MB | 211 |
| | Their lists load | 0.5 ms | 0.9 ms | 1.0 ms | 0 | 114.2 MB | 211 |
| 0 | After closing them | - | - | - | - | 114.2 MB | 11 |
| 1000 | Open | - | - | - | 0 | 134.8 MB | 2011 |
| | Saving | 2.3 ms | 5.6 ms | 5.6 ms | 0 | 141.3 MB | 2011 |
| | Everybody knows | 4.9 ms | 6.6 ms | 6.7 ms | 0 | 141.3 MB | 2011 |
| | Their lists load | 0.4 ms | 0.6 ms | 0.8 ms | 0 | 141.3 MB | 2011 |
| 0 | After closing them | - | - | - | - | 141.3 MB | 11 |
| 1000 | Open | - | - | - | 0 | 145.1 MB | 2011 |
| | Saving | 4.6 ms | 6.9 ms | 6.9 ms | 0 | 147.8 MB | 2011 |
| | Everybody knows | 5.1 ms | 6.8 ms | 7.2 ms | 0 | 147.8 MB | 2011 |
| | Their lists load | 0.4 ms | 0.6 ms | 0.8 ms | 0 | 147.8 MB | 2011 |
| 0 | After closing them | - | - | - | - | 147.8 MB | 11 |

### Two copies, with PostgreSQL

Each connection goes to one of the two, in turns. The memory and the files are the ones of both
together, without PostgreSQL:

| Requests | At once | Per second | p50 | p95 | p99 | Errors | Memory | Files |
|---|---|---|---|---|---|---|---|---|
| A script, compressed | 50 | 100552 | 0.4 ms | 1.0 ms | 1.6 ms | 0 | 33.3 MB | 26 |
| A page with a table | 50 | 3463 | 14.3 ms | 17.8 ms | 19.6 ms | 0 | 38.7 MB | 42 |
| A search | 50 | 3898 | 12.8 ms | 16.1 ms | 17.8 ms | 0 | 39.5 MB | 45 |
| The page, for a few | 5 | 2376 | 2.1 ms | 2.8 ms | 3.4 ms | 0 | 39.5 MB | 42 |
| Signing in | 40 | 92 | 455.8 ms | 567.0 ms | 593.5 ms | 0 | 268.0 MB | 43 |
| The page, meanwhile | 5 | 802 | 4.6 ms | 15.2 ms | 19.9 ms | 0 | 268.0 MB | 43 |

| Pages open | What | p50 | p95 | p99 | Errors | Memory | Files |
|---|---|---|---|---|---|---|---|
| 0 | Before | - | - | - | - | 268.0 MB | 43 |
| 1 | Open | - | - | - | 0 | 269.2 MB | 44 |
| | Saving | 5.7 ms | 7.6 ms | 7.6 ms | 0 | 269.3 MB | 45 |
| | Everybody knows | 5.7 ms | 7.6 ms | 7.6 ms | 0 | 269.3 MB | 45 |
| | Their lists load | 3.0 ms | 4.1 ms | 4.1 ms | 0 | 269.3 MB | 45 |
| 0 | After closing them | - | - | - | - | 269.3 MB | 42 |
| 100 | Open | - | - | - | 0 | 271.1 MB | 242 |
| | Saving | 4.9 ms | 5.9 ms | 5.9 ms | 0 | 271.5 MB | 243 |
| | Everybody knows | 5.5 ms | 895.4 ms | 905.6 ms | 0 | 271.5 MB | 243 |
| | Their lists load | 2.4 ms | 3.2 ms | 4.1 ms | 0 | 271.5 MB | 242 |
| 0 | After closing them | - | - | - | - | 271.6 MB | 42 |
| 1000 | Open | - | - | - | 0 | 292.9 MB | 2042 |
| | Saving | 6.9 ms | 7.5 ms | 7.5 ms | 0 | 301.1 MB | 2042 |
| | Everybody knows | 7.6 ms | 1003.8 ms | 1005.1 ms | 0 | 301.1 MB | 2042 |
| | Their lists load | 1.9 ms | 3.2 ms | 4.1 ms | 0 | 301.1 MB | 2042 |
| 0 | After closing them | - | - | - | - | 301.1 MB | 42 |
| 1000 | Open | - | - | - | 0 | 305.1 MB | 2042 |
| | Saving | 6.3 ms | 10.0 ms | 10.0 ms | 0 | 308.2 MB | 2042 |
| | Everybody knows | 9.5 ms | 499.0 ms | 994.3 ms | 0 | 308.2 MB | 2042 |
| | Their lists load | 1.9 ms | 3.0 ms | 3.6 ms | 0 | 308.2 MB | 2042 |
| 0 | After closing them | - | - | - | - | 308.2 MB | 42 |

Here a page takes longer because of its queries to the database. With several copies, "Everybody
knows" has two groups: whoever is in the copy that saved hears at once, and the others in up to a
second, because each copy asks the database once per second.

## What to know

- Signing in uses some 19 MB for each password, and four are checked at once. The process keeps
  about 100 MB for the next ones, and doesn't take more however many people sign in.
- Each page open is a connection to Zingy, and a proxy needs two: that one and the one of the
  browser. When a program reaches its limit of open files, nobody else can come in. The usual limit
  of a Linux service is 1024: raise it before having hundreds of people, with `LimitNOFILE` in
  the service of Zingy, and with `worker_connections` in nginx.
