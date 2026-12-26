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

> **Not measured yet.** Paste here `target/load/results.md`, from a quiet computer, with the
> version of Zingy and the date.

| Requests | At once | Per second | p50 | p95 | p99 | Errors | Memory | Files |
|---|---|---|---|---|---|---|---|---|
| A script, compressed | 50 | | | | | | | |
| A page with a table | 50 | | | | | | | |
| A search | 50 | | | | | | | |
| The page, for a few | 5 | | | | | | | |
| Signing in | 40 | | | | | | | |
| The page, meanwhile | 5 | | | | | | | |

| Pages open | What | p50 | p95 | p99 | Errors | Memory | Files |
|---|---|---|---|---|---|---|---|
| 0 | Before | | | | | | |
| 1, 100, 1000 and 1000 | Open | | | | | | |
| | Saving | | | | | | |
| | Everybody knows | | | | | | |
| | Their lists load | | | | | | |
| 0 | After closing them | | | | | | |

## What to know

- Signing in uses some 19 MB for each password, and four are checked at once. The process keeps
  about 100 MB for the next ones, and doesn't take more however many people sign in.
- Each page open is a connection to Zingy, and a proxy needs two: that one and the one of the
  browser. When a program reaches its limit of open files, nobody else can come in. The usual limit
  of a Linux service is 1024: raise it before having hundreds of people, with `LimitNOFILE` in
  the service of Zingy, and with `worker_connections` in nginx.
