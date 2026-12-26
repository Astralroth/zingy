# For whoever reviews the security

A map of the code, for someone who hasn't written it. What Zingy promises, and its known limits, are
in [SECURITY.md](../SECURITY.md). That is also where to report what you find.

## Starting

`cargo run -p demo` starts the demo with its data in memory, and its log has the link to create the
first account. `cargo run -p examples --bin accounts` uses the accounts of the library instead: the
beginning of the file says which database it needs. In the demo there are three roles, and each request
is only seen by whoever wrote it, editors and administrators.

## Where to look

| What | Where | What must be true |
|---|---|---|
| Requests from other sites | `zingy/src/security.rs` | None changes anything |
| Passwords, tokens and cookies | `zingy/src/auth.rs` | The database only has digests |
| Signing in, links and sessions | `zingy/src/accounts.rs`, `accounts/pages.rs`, `accounts/store.rs` | Changing the password closes the other sessions. A link works once |
| Who has an account | `/login` and `/forgot`, in `accounts/pages.rs` | Neither the answer nor its time says it |
| Second step | `accounts/second_step.rs`, `second_step/store.rs`, `second_step/totp.rs` | Nobody gets past it, and a code works once |
| Limits on attempts | `accounts/limits.rs`, `auth/shared.rs`, `zingy/src/client.rs` | They can't be avoided with headers, nor with many requests at once |
| Roles and what each one sees | `demo/src/account.rs`, `demo/src/requests.rs` | Also in the answers that are only a part of a page |
| Attached files | `demo/src/requests/files.rs`, `zingy/src/antivirus.rs` | They never open as a page |
| Live updates | `zingy/src/live.rs` | They only have names of events, never data |
| Figures | `zingy/src/metrics.rs` | Nothing without the token, and nothing about people |
| Connections | `zingy/src/serve.rs` | A few can't leave everybody else out |
| Emails | `zingy/src/mail.rs`, `accounts/emails.rs` | What people write can't add recipients or HTML |
| Queries | `zingy/src/statements.rs`, `demo/src/data/` | What people write is always a parameter |
| Excel files | `zingy/src/excel.rs` | What people write is never a formula |
| The browser | `zingy/assets/zingy.js` | It never makes HTML out of texts |

The tests next to each file try many of these on purpose, and are a good place to begin.

## Already looked at

On 26 December 2026, by those who write the code, so it doesn't count as a review:

- `cargo audit` found no known vulnerability in the 356 dependencies. It warns that `chrono` is no
  longer maintained.
- Outside of the tests, there is no `unsafe` nor HTML that isn't escaped, and the script has no `eval`.
