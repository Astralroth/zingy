# Security

## Reporting a problem

Please don't open a public issue. Use
[a private report](https://github.com/Astralroth/zingy/security/advisories/new) instead: only
whoever maintains Zingy sees it.

It helps to say:

- What someone could do with it, and what they need first: an account, a role, being on the
  same network.
- The steps to see it, on the demo if possible.
- The commit you tried, and which proxy and database if they matter.

Zingy is maintained in spare time, so there is no promised time to answer. Once it is corrected,
the report is published and mentions you, unless you prefer otherwise.

## Versions

Corrections go to `main` and to the next version on crates.io.

## What Zingy covers

The library blocks write requests from other sites, sends a policy that forbids inline scripts
and styles, and escapes texts through Maud. Its `Accounts`, and the demo with its own, add roles
and a limit on sign-in attempts. A way around any of these is a security problem.

These are known limits, not reports:

- HTTPS is up to the proxy, as [deploy/README.md](deploy/README.md) explains.
- Attached files aren't scanned for viruses.
- There is no second step to sign in, and the limit on attempts restarts with the application.

Nobody from outside has reviewed the code yet. Take it into account before using it with
sensitive data.
