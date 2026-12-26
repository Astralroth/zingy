use super::*;
use std::collections::HashSet;

#[test]
fn reads_codes_as_people_write_them() {
    for (typed, code) in [("123456", "123456"), (" 123 456 ", "123456"), ("12", "12")] {
        assert!(matches!(Code::read(typed), Code::App(read) if read == code));
    }
    for typed in [
        "ABCD-EFGH-2345-MNOP",
        "abcd efgh 2345 mnop",
        "ABCDEFGH2345MNOP",
    ] {
        assert!(matches!(Code::read(typed), Code::Recovery(read) if read == "ABCDEFGH2345MNOP"));
    }
}

#[test]
fn makes_different_recovery_codes() {
    let (shown, digests) = recovery_codes(7).unwrap();
    let all: HashSet<_> = shown.lines().collect();
    assert_eq!((all.len(), digests.len()), (10, 10));
    for (code, digest) in shown.lines().zip(&digests) {
        assert_eq!(code.len(), 19);
        let Code::Recovery(code) = Code::read(code) else {
            panic!("{code}");
        };
        assert_eq!(*digest, recovery_digest(7, &code));
        assert_ne!(*digest, recovery_digest(8, &code));
    }
}

#[cfg(feature = "testing")]
mod with_a_database {
    use super::*;
    use crate::{
        Database, Migrations,
        accounts::{
            Saved, store as accounts_store,
            tests::with_a_database::{
                OTHER, PASSWORD, app as new_app, clean, copy, enter, is_in, path, someone, token,
            },
        },
        test_database::{self, count, run},
        testing::{TestAnswer, TestApp},
    };

    #[cfg(feature = "postgres")]
    #[tokio::test]
    #[ignore = "needs PostgreSQL"]
    async fn postgres() {
        test_database::postgres("second_step", passes_everything).await;
    }

    #[cfg(feature = "mysql")]
    #[tokio::test]
    #[ignore = "needs MySQL"]
    async fn mysql() {
        test_database::mysql("second_step", passes_everything).await;
    }

    #[cfg(feature = "sqlserver")]
    #[tokio::test]
    #[ignore = "needs SQL Server"]
    async fn sql_server() {
        test_database::sql_server("second_step", passes_everything).await;
    }

    async fn passes_everything(db: Database) {
        upgrades_a_database_with_accounts(&db).await;
        without_it_nothing_changes(&db).await;
        sets_it_up(&db).await;
        asks_for_the_code(&db).await;
        nothing_else_gets_in(&db).await;
        uses_each_code_once(&db).await;
        accepts_a_clock_that_is_a_little_wrong(&db).await;
        uses_each_recovery_code_once(&db).await;
        limits_the_codes(&db).await;
        shares_the_limits(&db).await;
        a_link_does_not_skip_it(&db).await;
        a_password_only_session_is_not_enough(&db).await;
        keeps_it_when_the_password_changes(&db).await;
        loses_against_a_change(&db).await;
        is_set_up_first_if_required(&db).await;
        is_required_when_the_role_changes(&db).await;
        turns_it_off(&db).await;
        replaces_the_recovery_codes(&db).await;
        removes_the_one_of_someone(&db).await;
        encrypts_with_a_key(&db).await;
        #[cfg(all(feature = "mail", feature = "jobs"))]
        tells_by_email(&db).await;
    }

    fn optional(db: &Database) -> Accounts {
        copy(db).second_step(SecondStep::optional())
    }

    fn required(db: &Database) -> Accounts {
        copy(db).second_step(SecondStep::required(["admin"]))
    }

    /// The current step, with some seconds left so that it is still the same in the checks.
    async fn current(db: &Database) -> i64 {
        loop {
            let now = store::now(db).await.unwrap();
            if now % 30_000 < 20_000 {
                return now / 30_000;
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }

    /// Someone with a second step. Returns what the app has, and the recovery codes.
    async fn with_step(
        accounts: &Accounts,
        email: &str,
        role: &str,
    ) -> (Account, Secret, Vec<String>) {
        let account = someone(accounts, email, role).await;
        let secret = Secret::new().unwrap();
        let cipher = accounts.step().unwrap().cipher();
        let kept = cipher.close(account.id, &secret).unwrap();
        let (codes, digests) = recovery_codes(account.id).unwrap();
        let account = store::turn_on(&accounts.0.db, &account, &kept, 0, &digests).await;
        let codes = codes.lines().map(str::to_owned).collect();
        (account.unwrap().unwrap(), secret, codes)
    }

    /// The code of the app now, as if none had been used.
    async fn code(db: &Database, secret: &Secret) -> String {
        run(db, "UPDATE zingy_second_steps SET last_step = 0").await;
        secret.code(current(db).await)
    }

    async fn send_code(app: &TestApp, code: &str) -> TestAnswer {
        let form = [("next", "/orders?view=all"), ("code", code)];
        app.post("/login/code").hx().form(form).await
    }

    async fn waits(app: &TestApp, email: &str) {
        assert_eq!(enter(app, email, PASSWORD).await, 200);
        app.get("/login/code").await.assert_status(200);
    }

    /// The part of a page between two texts.
    fn between<'a>(page: &'a str, start: &str, end: &str) -> &'a str {
        let rest = page.split_once(start).expect(start).1;
        rest.split_once(end).unwrap().0
    }

    /// Sets it up in its page. Returns the last answer, and what the app has.
    async fn set_up(db: &Database, app: &TestApp, url: &str) -> (TestAnswer, Secret) {
        let page = app.get(url).await;
        page.assert_status(200);
        let value = |name: &str| {
            let start = format!("name=\"{name}\" value=\"");
            between(page.body(), &start, "\"").to_owned()
        };
        let secret = Secret::read(&value("secret")).unwrap();
        let code = secret.code(current(db).await);
        let form = [
            ("next", value("next")),
            ("secret", secret.text()),
            ("code", code),
            ("current", PASSWORD.into()),
        ];
        (app.post(PAGE).hx().form(form).await, secret)
    }

    /// As it was in the version 0.3.0, with someone who has signed in.
    async fn upgrades_a_database_with_accounts(db: &Database) {
        let before = &accounts_store::MIGRATIONS[..3];
        Migrations::of_zingy("accounts", before)
            .run(db)
            .await
            .unwrap();
        let hash = crate::auth::hash_password(PASSWORD.into()).await.unwrap();
        run(
            db,
            &format!(
                "INSERT INTO zingy_accounts (name, email, email_key, role, password)
                 VALUES ('Ana', 'ana@example.com', 'ana@example.com', 'admin', '{hash}')"
            ),
        )
        .await;
        let sql = "INSERT INTO zingy_sessions (digest, account_id, epoch, expires_at)
                   SELECT @P1, id, epoch, {now} + 1000000 FROM zingy_accounts";
        let digest = hex("session");
        let values = [crate::statements::Value::Text(&digest)];
        crate::statements::change(db, sql, &values).await.unwrap();

        let accounts = copy(db);
        accounts.prepare().await.unwrap();
        accounts.prepare().await.unwrap();
        let app = new_app(&accounts);
        app.set_cookie("__Host-session=session; Path=/");
        assert!(is_in(&app).await);
        assert_eq!(enter(&app, "ana@example.com", PASSWORD).await, 200);
        assert!(is_in(&app).await);
        clean(db).await;
    }

    async fn without_it_nothing_changes(db: &Database) {
        let accounts = copy(db);
        let app = new_app(&accounts);
        someone(&accounts, "ana@example.com", "admin").await;
        let form = [("email", "ana@example.com"), ("password", PASSWORD)];
        let entered = app.post("/login").hx().form(form).await;
        entered.assert_redirect("/");
        assert!(is_in(&app).await);
        app.get("/account").await.assert_no_html("second-step");
        for url in ["/login/code", PAGE, "/account/second-step/change"] {
            app.get(url).await.assert_status(404);
            app.post(url).await.assert_status(404);
        }
        clean(db).await;
    }

    async fn sets_it_up(db: &Database) {
        let accounts = optional(db);
        let app = new_app(&accounts);
        let phone = app.another_person();
        let ana = someone(&accounts, "ana@example.com", "editor").await;
        for app in [&app, &phone] {
            assert_eq!(enter(app, "ana@example.com", PASSWORD).await, 200);
            assert!(is_in(app).await);
        }
        let page = app.get("/account").await;
        page.assert_html("href=\"/account/second-step\"");
        let page = app.get(PAGE).await;
        page.assert_header("cache-control", "no-store")
            .assert_html("<svg")
            .assert_html("otpauth://totp/Tasks:ana%40example.com?secret=");
        let secret = between(page.body(), "name=\"secret\" value=\"", "\"");
        let secret = Secret::read(secret).unwrap();
        // Another one each time.
        app.get(PAGE).await.assert_no_html(&secret.text());

        let step = current(db).await;
        let (right, old) = (secret.code(step), secret.code(step - 2));
        let send = |code: &str, password: &str| {
            let secret = secret.text();
            app.post(PAGE).hx().form([
                ("secret", secret.as_str()),
                ("code", code),
                ("current", password),
            ])
        };
        for (code, password, says) in [
            ("", PASSWORD, "Fill in this field"),
            (&old, PASSWORD, "That code is wrong"),
            (&right, "wrong", "not your current password"),
        ] {
            let answer = send(code, password).await;
            // With the same key, which is already in the app.
            answer
                .assert_status(422)
                .assert_text(says)
                .assert_html(&secret.text());
        }
        let none = [("secret", "wrong"), ("code", &right), ("current", PASSWORD)];
        app.post(PAGE).hx().form(none).await.assert_status(404);
        assert_eq!(count(db, "zingy_second_steps").await, 0);

        // Pressed twice.
        let (one, two) = tokio::join!(async { send(&right, PASSWORD).await }, async {
            send(&right, PASSWORD).await
        });
        let done: Vec<_> = [&one, &two]
            .into_iter()
            // The other one may arrive when its session is already closed.
            .filter(|answer| answer.status() == 200 && answer.redirect().is_none())
            .collect();
        assert_eq!(done.len(), 1, "{one:?} {two:?}");
        done[0]
            .assert_text("The second step is on")
            .assert_header("cache-control", "no-store");
        assert_eq!(count(db, "zingy_recovery_codes").await, 10);
        app.set_cookie(done[0].header("set-cookie").unwrap());
        assert!(is_in(&app).await && !is_in(&phone).await);
        // They are shown only once, and the database doesn't have them.
        let shown = done[0].body().matches('-').count();
        assert!(shown >= 30, "{}", done[0].body());
        let page = app.get(PAGE).await;
        page.assert_text("Recovery codes left: 10")
            .assert_no_html(&secret.text());
        let all = accounts.second_steps().await.unwrap();
        assert_eq!(all, HashSet::from([ana.id]));
        // The code that set it up doesn't sign in.
        waits(&phone, "ana@example.com").await;
        send_code(&phone, &right).await.assert_status(422);
        clean(db).await;
    }

    async fn asks_for_the_code(db: &Database) {
        let accounts = optional(db);
        let app = new_app(&accounts);
        let (_, secret, _) = with_step(&accounts, "ana@example.com", "editor").await;
        someone(&accounts, "eva@example.com", "editor").await;
        // With the wrong password, there is nothing about it.
        let login = async |email: &str, password: &str| {
            let form = [
                ("next", "/orders?view=all"),
                ("email", email),
                ("password", password),
            ];
            app.post("/login").hx().form(form).await
        };
        let answers = [
            login("ana@example.com", "wrong").await,
            login("eva@example.com", "wrong").await,
        ];
        assert_eq!(answers.each_ref().map(TestAnswer::status), [422, 422]);
        assert!(
            answers
                .iter()
                .all(|answer| answer.header("set-cookie").is_none())
        );
        let bodies = answers.each_ref().map(|answer| {
            let body = answer.body();
            body.replace("ana@", "").replace("eva@", "")
        });
        assert_eq!(bodies[0], bodies[1]);

        let answer = login("ana@example.com", PASSWORD).await;
        answer.assert_redirect("/login/code?next=/orders%3Fview%3Dall");
        let cookie = answer.header("set-cookie").unwrap();
        for part in ["__Host-sign-in=", "HttpOnly", "Secure", "Max-Age=600"] {
            assert!(cookie.contains(part), "{cookie}");
        }
        assert!(!cookie.contains("__Host-session"));
        let secret_of_cookie = cookie.split(['=', ';']).nth(1).unwrap();
        let kept = |digest: &str| format!("zingy_sign_ins WHERE digest = '{digest}'");
        assert_eq!(count(db, &kept(secret_of_cookie)).await, 0);
        assert_eq!(count(db, &kept(&hex(secret_of_cookie))).await, 1);
        assert_eq!(count(db, "zingy_sessions").await, 0);

        let page = app.get("/login/code?next=/orders%3Fview%3Dall").await;
        page.assert_status(200)
            .assert_header("cache-control", "no-store")
            .assert_no_text("Private link")
            .assert_html("recovery=true");
        for (wrong, says) in [
            ("", "Fill in this field"),
            ("12345", "That code is wrong"),
            ("ABCD", "recovery code is wrong"),
        ] {
            let answer = send_code(&app, wrong).await;
            answer.assert_status(422).assert_text(says);
        }
        assert!(!is_in(&app).await);
        let right = code(db, &secret).await;
        let entered = send_code(&app, &format!("{} {}", &right[..3], &right[3..])).await;
        entered.assert_redirect("/orders?view=all");
        assert!(is_in(&app).await);
        assert_eq!(count(db, "zingy_sign_ins").await, 0);

        // Only to its own addresses.
        let app = app.another_person();
        waits(&app, "ana@example.com").await;
        let right = code(db, &secret).await;
        let form = [("next", "//other.site"), ("code", &right)];
        let entered = app.post("/login/code").hx().form(form).await;
        entered.assert_redirect("/");
        clean(db).await;
    }

    async fn nothing_else_gets_in(db: &Database) {
        let accounts = optional(db);
        let app = new_app(&accounts);
        let (ana, secret, _) = with_step(&accounts, "ana@example.com", "admin").await;
        let (_, other, _) = with_step(&accounts, "eva@example.com", "admin").await;
        let right = code(db, &secret).await;
        // Without the password.
        app.get("/login/code").await.assert_redirect("/login");
        let answer = send_code(&app, &right).await;
        answer.assert_status(422).assert_text("Sign in again");
        assert!(!is_in(&app).await);

        waits(&app, "ana@example.com").await;
        for url in ["/", "/orders", "/settings", "/reports", "/account", PAGE] {
            let answer = app.get(url).await;
            assert!(answer.redirect().unwrap().starts_with("/login"), "{url}");
        }
        for url in ["/orders", "/account", "/account/sessions", PAGE] {
            let answer = app.post(url).hx().form([("what", "off")]).await;
            assert!(answer.redirect().unwrap().starts_with("/login"), "{url}");
        }
        // What waits for the code isn't a session, even with its name.
        let answer = app.post("/login").hx();
        let answer = answer.form([("email", "ana@example.com"), ("password", PASSWORD)]);
        let waiting = answer.await.header("set-cookie").unwrap().to_owned();
        let thief = app.another_person();
        thief.set_cookie(waiting.replace("sign-in", "session"));
        assert!(!is_in(&thief).await);

        // The code of someone else.
        let theirs = code(db, &other).await;
        send_code(&app, &theirs).await.assert_status(422);
        assert!(!is_in(&app).await);
        // Too late.
        run(db, "UPDATE zingy_sign_ins SET expires_at = 1").await;
        let answer = send_code(&app, &right).await;
        answer.assert_status(422).assert_text("Sign in again");
        app.get("/login/code?next=/orders")
            .await
            .assert_redirect("/login?next=/orders");
        // They are deleted.
        waits(&app, "ana@example.com").await;
        assert_eq!(count(db, "zingy_sign_ins").await, 1);
        // The application can still open one by itself, such as in tests.
        app.set_cookie(accounts.start_session(&ana).await.unwrap());
        assert!(is_in(&app).await);
        clean(db).await;
    }

    async fn uses_each_code_once(db: &Database) {
        // Two copies of the application, each one with its limits.
        let (one, two) = (optional(db), optional(db));
        let (ana, secret, _) = with_step(&one, "ana@example.com", "editor").await;
        for round in 0..5 {
            // The ones that lose count as wrong.
            for copy in [&one, &two] {
                copy.0
                    .limits
                    .code
                    .clear(&format!("{} 127.0.0.1", ana.id))
                    .await;
            }
            let apps = [new_app(&one), new_app(&one), new_app(&two), new_app(&two)];
            for app in &apps {
                waits(app, "ana@example.com").await;
            }
            let right = code(db, &secret).await;
            let send = async |app: &TestApp| send_code(app, &right).await.status();
            let [a, b, c, d] = &apps;
            let all = tokio::join!(send(a), send(b), send(c), send(d));
            let mut all: [u16; 4] = all.into();
            all.sort_unstable();
            assert_eq!(all, [200, 422, 422, 422], "{round}");
            // Nor later.
            let late = new_app(&one);
            waits(&late, "ana@example.com").await;
            send_code(&late, &right).await.assert_status(422);
        }
        // The same browser, with two codes that are right: it only opens one session.
        run(db, "DELETE FROM zingy_sessions").await;
        let app = new_app(&one);
        waits(&app, "ana@example.com").await;
        run(db, "UPDATE zingy_second_steps SET last_step = 0").await;
        let step = current(db).await;
        let (before, after) = (secret.code(step - 1), secret.code(step + 1));
        tokio::join!(async { send_code(&app, &before).await }, async {
            send_code(&app, &after).await
        });
        assert_eq!(count(db, "zingy_sessions").await, 1);
        clean(db).await;
    }

    async fn accepts_a_clock_that_is_a_little_wrong(db: &Database) {
        let accounts = optional(db);
        let app = new_app(&accounts);
        let (_, secret, _) = with_step(&accounts, "ana@example.com", "editor").await;
        for (away, status) in [(-2, 422), (2, 422), (-1, 200), (0, 200), (1, 200), (0, 422)] {
            waits(&app, "ana@example.com").await;
            let code = secret.code(current(db).await + away);
            let answer = send_code(&app, &code).await;
            assert_eq!(answer.status(), status, "{away}");
        }
        clean(db).await;
    }

    async fn uses_each_recovery_code_once(db: &Database) {
        let (one, two) = (optional(db), optional(db));
        let (_, _, codes) = with_step(&one, "ana@example.com", "editor").await;
        let (_, _, theirs) = with_step(&one, "eva@example.com", "editor").await;
        let apps = [new_app(&one), new_app(&two)];
        for app in &apps {
            waits(app, "ana@example.com").await;
        }
        let page = apps[0].get("/login/code?recovery=true&next=/orders").await;
        page.assert_text("Recovery code")
            .assert_html("href=\"/login/code?next=/orders\"");
        send_code(&apps[0], &theirs[0]).await.assert_status(422);
        let typed = codes[0].to_lowercase().replace('-', " ");
        let (a, b) = tokio::join!(send_code(&apps[0], &codes[0]), send_code(&apps[1], &typed));
        let mut both = [a.status(), b.status()];
        both.sort_unstable();
        assert_eq!(both, [200, 422]);
        assert_eq!(count(db, "zingy_recovery_codes").await, 19);
        clean(db).await;
    }

    async fn limits_the_codes(db: &Database) {
        let accounts = optional(db);
        let app = new_app(&accounts);
        let (_, secret, codes) = with_step(&accounts, "ana@example.com", "editor").await;
        for n in 0..10 {
            // Signing in again doesn't give more.
            if n % 4 == 0 {
                waits(&app, "ana@example.com").await;
            }
            send_code(&app, "ABCD").await.assert_status(422);
        }
        let right = code(db, &secret).await;
        for code in [&right, &codes[0]] {
            let answer = send_code(&app, code).await;
            answer.assert_status(429).assert_text("in 15 minutes");
        }
        assert!(!is_in(&app).await);

        // Someone else who knows the password uses up the codes of the app, from many addresses.
        // The owner has the others.
        let thief = app.another_person();
        waits(&thief, "ana@example.com").await;
        let from = async |app: &TestApp, address: &str, code: &str| {
            let request = app.post("/login/code").hx();
            let request = request.header("x-forwarded-for", address);
            request.form([("code", code)]).await
        };
        let mut blocked = 0;
        for n in 1..=30 {
            let answer = from(&thief, &format!("203.0.113.{n}"), "12345").await;
            blocked += usize::from(answer.status() == 429);
        }
        assert_eq!(blocked, 0);
        let answer = from(&app, "198.51.100.7", &right).await;
        answer.assert_status(429).assert_text("Use a recovery code");
        let entered = from(&app, "198.51.100.7", &codes[0]).await;
        entered.assert_status(200);
        assert!(is_in(&app).await);
        clean(db).await;
    }

    /// Two copies behind a proxy, which sends each request to the other one.
    async fn shares_the_limits(db: &Database) {
        let copies = [optional(db), optional(db)].map(Accounts::share_limits);
        copies[0].prepare().await.unwrap();
        let (_, secret, codes) = with_step(&copies[0], "ana@example.com", "editor").await;
        let apps = copies.each_ref().map(new_app);
        for app in &apps {
            waits(app, "ana@example.com").await;
        }
        let from = async |n: usize, address: &str, code: &str| {
            let request = apps[n % 2].post("/login/code").hx();
            let request = request.header("x-forwarded-for", address);
            request.form([("code", code)]).await
        };
        // Of each address, 10 in all.
        for n in 0..10 {
            from(n, "203.0.113.1", "12345").await.assert_status(422);
        }
        let right = code(db, &secret).await;
        for n in 0..2 {
            let answer = from(n, "203.0.113.1", &right).await;
            answer.assert_status(429).assert_text("in 15 minutes");
        }
        // Of the app, 30 from anywhere.
        for n in 0..20 {
            let address = format!("198.51.100.{n}");
            from(n, &address, "12345").await.assert_status(422);
        }
        for n in 0..2 {
            let answer = from(n, "192.0.2.1", &right).await;
            answer.assert_status(429).assert_text("Use a recovery code");
        }
        from(1, "192.0.2.1", &codes[0]).await.assert_status(200);
        assert!(is_in(&apps[1]).await);
        run(db, "DROP TABLE zingy_attempts").await;
        run(db, "DELETE FROM zingy_migrations WHERE owner = 'attempts'").await;
        clean(db).await;
    }

    async fn a_link_does_not_skip_it(db: &Database) {
        let accounts = optional(db);
        let app = new_app(&accounts);
        let (ana, secret, _) = with_step(&accounts, "ana@example.com", "editor").await;
        let link = accounts.password_link(ana.id).await.unwrap();
        app.get(path(&link)).await.assert_status(200);
        let form = [
            ("token", token(&link)),
            ("password", OTHER),
            ("repeat", OTHER),
        ];
        let answer = app.post("/password").hx().form(form).await;
        answer.assert_redirect("/login/code");
        assert!(!is_in(&app).await);
        assert_eq!(count(db, "zingy_sessions").await, 0);
        let right = code(db, &secret).await;
        send_code(&app, &right).await.assert_status(200);
        assert!(is_in(&app).await);
        clean(db).await;
    }

    /// One that was opened before the application asked for the code.
    async fn a_password_only_session_is_not_enough(db: &Database) {
        let (before, after) = (copy(db), optional(db));
        with_step(&after, "ana@example.com", "editor").await;
        let app = new_app(&before);
        let form = [("email", "ana@example.com"), ("password", PASSWORD)];
        let answer = app.post("/login").hx().form(form).await;
        assert!(is_in(&app).await);
        let app = new_app(&after);
        app.set_cookie(answer.header("set-cookie").unwrap());
        assert!(!is_in(&app).await);
        app.get(PAGE)
            .await
            .assert_redirect("/login?next=/account/second-step");
        clean(db).await;
    }

    async fn keeps_it_when_the_password_changes(db: &Database) {
        let accounts = optional(db);
        let app = new_app(&accounts);
        let (_, secret, _) = with_step(&accounts, "ana@example.com", "editor").await;
        waits(&app, "ana@example.com").await;
        let right = code(db, &secret).await;
        send_code(&app, &right).await.assert_status(200);
        app.post("/account/sessions").hx().await.assert_status(200);
        assert!(is_in(&app).await);
        let form = [
            ("current", PASSWORD),
            ("password", OTHER),
            ("repeat", OTHER),
        ];
        let answer = app.post("/account").hx().form(form).await;
        answer.assert_status(200);
        assert!(is_in(&app).await);
        app.get(PAGE).await.assert_text("It is on");
        clean(db).await;
    }

    /// The password or the account changes while someone looks for the code.
    async fn loses_against_a_change(db: &Database) {
        let accounts = optional(db);
        let app = new_app(&accounts);
        let (ana, secret, _) = with_step(&accounts, "ana@example.com", "editor").await;
        waits(&app, "ana@example.com").await;
        let hash = crate::auth::hash_password(PASSWORD.into()).await.unwrap();
        let set = accounts_store::set_password(db, &ana, &hash, None).await;
        set.unwrap().unwrap();
        let right = code(db, &secret).await;
        send_code(&app, &right).await.assert_text("Sign in again");
        waits(&app, "ana@example.com").await;
        let mut ana = accounts.get(ana.id).await.unwrap();
        ana.active = false;
        assert_eq!(accounts.update(&ana).await.unwrap(), Saved::Yes);
        send_code(&app, &right).await.assert_text("Sign in again");
        assert_eq!(count(db, "zingy_sessions").await, 0);
        clean(db).await;
    }

    async fn is_set_up_first_if_required(db: &Database) {
        let accounts = required(db);
        let app = new_app(&accounts);
        // From the first account.
        let link = accounts.setup_link().await.unwrap().unwrap();
        let form = [
            ("token", token(&link)),
            ("name", "Ana"),
            ("email", "ana@example.com"),
            ("password", PASSWORD),
            ("repeat", PASSWORD),
        ];
        let answer = app.post("/setup").hx().form(form).await;
        answer.assert_redirect("/");
        for (url, goes) in [
            ("/", PAGE),
            ("/account", "/account/second-step?next=/account"),
            ("/settings", "/account/second-step?next=/settings"),
            ("/admin/users", "/account/second-step?next=/admin/users"),
        ] {
            app.get(url).await.assert_redirect(goes);
        }
        for url in ["/orders", "/account", "/account/sessions"] {
            app.post(url).hx().await.assert_redirect(PAGE);
        }
        let cookie = answer.header("set-cookie").unwrap();
        let mut headers = HeaderMap::new();
        let cookie = cookie.split(';').next().unwrap();
        headers.insert(header::COOKIE, cookie.parse().unwrap());
        assert!(accounts.who(&headers).await.unwrap().is_none());

        let url = "/account/second-step?next=/orders%3Fview%3Dall";
        let page = app.get(url).await;
        page.assert_text("needs a second step")
            .assert_text("Sign out")
            .assert_no_text("Private link");
        let (answer, secret) = set_up(db, &app, url).await;
        answer
            .assert_status(200)
            .assert_no_text("needs a second step")
            .assert_html("href=\"/orders?view=all\"");
        app.get("/settings").await.assert_status(200);
        // From then on, it is like any other.
        let phone = app.another_person();
        waits(&phone, "ana@example.com").await;
        let right = code(db, &secret).await;
        send_code(&phone, &right).await.assert_status(200);
        phone.get("/settings").await.assert_status(200);

        // The other roles aren't asked, and those the application signs in aren't either.
        someone(&accounts, "eva@example.com", "editor").await;
        let eva = app.another_person();
        assert_eq!(enter(&eva, "eva@example.com", PASSWORD).await, 200);
        assert!(is_in(&eva).await);
        let new = accounts.create("Leo", "leo@example.com", "admin").await;
        let test = app.another_person();
        test.set_cookie(
            accounts
                .start_session(&new.unwrap().unwrap())
                .await
                .unwrap(),
        );
        test.get("/settings").await.assert_status(200);
        // Without a password there is nothing to add.
        test.get("/account").await.assert_text("Second step");
        test.get(PAGE)
            .await
            .assert_status(200)
            .assert_text("has no password here");
        clean(db).await;
    }

    async fn is_required_when_the_role_changes(db: &Database) {
        let accounts = required(db);
        let app = new_app(&accounts);
        let eva = someone(&accounts, "eva@example.com", "editor").await;
        assert_eq!(enter(&app, "eva@example.com", PASSWORD).await, 200);
        assert!(is_in(&app).await);
        let mut eva = accounts.get(eva.id).await.unwrap();
        eva.role = "admin".into();
        assert_eq!(accounts.update(&eva).await.unwrap(), Saved::Yes);
        assert!(!is_in(&app).await);
        app.get("/settings")
            .await
            .assert_redirect("/account/second-step?next=/settings");
        // An error doesn't let them out of there.
        let wrong = [("secret", "x"), ("code", "1"), ("current", PASSWORD)];
        app.post(PAGE).hx().form(wrong).await.assert_status(404);
        assert!(!is_in(&app).await);
        set_up(db, &app, PAGE).await.0.assert_status(200);
        app.get("/settings").await.assert_status(200);
        clean(db).await;
    }

    async fn change_it(app: &TestApp, what: &str, code: &str, password: &str) -> TestAnswer {
        let form = [("what", what), ("code", code), ("current", password)];
        app.post("/account/second-step/change")
            .hx()
            .form(form)
            .await
    }

    async fn turns_it_off(db: &Database) {
        let accounts = required(db);
        let app = new_app(&accounts);
        let (ana, secret, codes) = with_step(&accounts, "ana@example.com", "editor").await;
        for app in [&app, &app.another_person()] {
            app.set_cookie(accounts.start_session(&ana).await.unwrap());
        }
        let right = code(db, &secret).await;
        let answer = change_it(&app, "off", &right, "wrong").await;
        answer
            .assert_status(422)
            .assert_text("not your current password");
        let answer = change_it(&app, "off", "12345", PASSWORD).await;
        answer.assert_status(422).assert_text("That code is wrong");
        // Changing the password again and again doesn't give more codes to guess.
        for _ in 0..9 {
            change_it(&app, "off", "12345", PASSWORD)
                .await
                .assert_status(422);
            accounts.0.limits.change.clear(&ana.id.to_string()).await;
        }
        let blocked = change_it(&app, "off", &right, PASSWORD).await;
        blocked.assert_status(429);
        assert_eq!(accounts.second_steps().await.unwrap().len(), 1);
        assert!(is_in(&app).await);

        let accounts = required(db);
        let app = new_app(&accounts);
        app.set_cookie(accounts.start_session(&ana).await.unwrap());
        let phone = app.another_person();
        phone.set_cookie(accounts.start_session(&ana).await.unwrap());
        let answer = change_it(&app, "off", &codes[3], PASSWORD).await;
        answer
            .assert_status(200)
            .assert_text("The second step is off");
        assert!(is_in(&app).await && !is_in(&phone).await);
        for table in ["zingy_second_steps", "zingy_recovery_codes"] {
            assert_eq!(count(db, table).await, 0);
        }
        assert_eq!(enter(&phone, "ana@example.com", PASSWORD).await, 200);
        assert!(is_in(&phone).await);
        // The session that had it doesn't count any more.
        let mut ana = accounts.get(ana.id).await.unwrap();
        ana.role = "admin".into();
        assert_eq!(accounts.update(&ana).await.unwrap(), Saved::Yes);
        assert!(!is_in(&app).await);
        // Whoever needs it sets it up again.
        let (_, secret) = set_up(db, &app, PAGE).await;
        let right = code(db, &secret).await;
        change_it(&app, "off", &right, PASSWORD)
            .await
            .assert_redirect(PAGE);
        app.get("/settings")
            .await
            .assert_redirect("/account/second-step?next=/settings");
        clean(db).await;
    }

    async fn replaces_the_recovery_codes(db: &Database) {
        let accounts = optional(db);
        let app = new_app(&accounts);
        let (ana, _, old) = with_step(&accounts, "ana@example.com", "editor").await;
        app.set_cookie(accounts.start_session(&ana).await.unwrap());
        let answer = change_it(&app, "codes", &old[0], PASSWORD).await;
        answer.assert_status(200).assert_text("no longer work");
        assert!(is_in(&app).await);
        assert_eq!(count(db, "zingy_recovery_codes").await, 10);
        assert!(old.iter().all(|code| !answer.body().contains(code)));
        let phone = app.another_person();
        waits(&phone, "ana@example.com").await;
        send_code(&phone, &old[1]).await.assert_status(422);
        // Two at once leave ten, of one of them.
        let new = || recovery_codes(ana.id).unwrap().1;
        let (one, two) = (new(), new());
        let both = tokio::join!(
            store::new_codes(db, &ana, &one),
            store::new_codes(db, &ana, &two)
        );
        assert!(both.0.unwrap() && both.1.unwrap());
        assert_eq!(count(db, "zingy_recovery_codes").await, 10);
        clean(db).await;
    }

    async fn removes_the_one_of_someone(db: &Database) {
        let accounts = required(db);
        let app = new_app(&accounts);
        let (ana, _, _) = with_step(&accounts, "ana@example.com", "admin").await;
        app.set_cookie(accounts.start_session(&ana).await.unwrap());
        let phone = app.another_person();
        waits(&phone, "ana@example.com").await;
        assert!(accounts.remove_second_step(ana.id).await.unwrap());
        assert!(!is_in(&app).await);
        phone.get("/login/code").await.assert_redirect("/login");
        assert!(accounts.second_steps().await.unwrap().is_empty());
        assert_eq!(count(db, "zingy_recovery_codes").await, 0);
        // With the password, only to set up another one.
        assert_eq!(enter(&phone, "ana@example.com", PASSWORD).await, 200);
        phone.get("/").await.assert_redirect(PAGE);
        assert!(!accounts.remove_second_step(ana.id).await.unwrap());
        // It had none, so nothing was closed.
        phone.get("/").await.assert_redirect(PAGE);
        let missing = accounts.remove_second_step(-1).await;
        assert!(matches!(missing, Err(WebError::NotFound)));
        clean(db).await;
    }

    /// What each person receives when theirs changes, whoever changes it.
    #[cfg(all(feature = "mail", feature = "jobs"))]
    async fn tells_by_email(db: &Database) {
        use crate::{Jobs, accounts::tests::with_a_database::by_email::Copy};
        Jobs::new(db.clone()).prepare().await.unwrap();
        let mut copy = Copy::new(db);
        // It comes after the emails, and so do its texts.
        let step = SecondStep::optional().texts(SecondStepTexts {
            off_subject: "Sin segundo paso en {site}".into(),
            ..SecondStepTexts::default()
        });
        copy.accounts = copy.accounts.second_step(step);
        let (accounts, app) = (&copy.accounts, new_app(&copy.accounts));
        let expect = |emails: Vec<String>, subject: &str, says: &str| {
            assert_eq!(emails.len(), 1, "{subject}");
            let email = &emails[0];
            assert!(email.contains(&format!("Subject: {subject}")), "{email}");
            assert!(email.contains(says), "{email}");
            assert!(email.contains("https://tasks.example.com/forgot"));
            assert!(!email.contains('{'), "{email}");
        };

        let ana = someone(accounts, "ana@example.com", "editor").await;
        app.set_cookie(accounts.start_session(&ana).await.unwrap());
        let (answer, secret) = set_up(db, &app, PAGE).await;
        answer.assert_status(200);
        // The job doesn't have the address.
        let job = "zingy_jobs WHERE name = 'zingy account news' AND content NOT LIKE '%@%'";
        assert_eq!(count(db, job).await, 1);
        let emails = copy.sent(db).await;
        assert!(emails[0].contains("RCPT TO:<ana@example.com>"));
        expect(emails, "The second step is on in Tasks", "Hello, Ana");
        app.set_cookie(answer.header("set-cookie").unwrap());
        let wrong = change_it(&app, "off", "12345", PASSWORD).await;
        wrong.assert_status(422);
        assert!(copy.sent(db).await.is_empty());
        let right = code(db, &secret).await;
        let off = change_it(&app, "off", &right, PASSWORD).await;
        off.assert_status(200);
        expect(
            copy.sent(db).await,
            "Sin segundo paso en Tasks",
            "is enough",
        );

        let (eva, ..) = with_step(accounts, "eva@example.com", "editor").await;
        assert!(accounts.remove_second_step(eva.id).await.unwrap());
        assert!(!accounts.remove_second_step(eva.id).await.unwrap());
        let subject = "The second step was removed in Tasks";
        expect(copy.sent(db).await, subject, "has removed");

        // Signing in with a recovery code, but not with one of the app.
        let (_, secret, codes) = with_step(accounts, "ivo@example.com", "editor").await;
        waits(&app, "ivo@example.com").await;
        let right = code(db, &secret).await;
        send_code(&app, &right).await.assert_status(200);
        assert!(copy.sent(db).await.is_empty());
        let other = app.another_person();
        waits(&other, "ivo@example.com").await;
        send_code(&other, "AAAA-AAAA").await.assert_status(422);
        assert!(copy.sent(db).await.is_empty());
        send_code(&other, &codes[0]).await.assert_status(200);
        let subject = "A recovery code was used in Tasks";
        expect(copy.sent(db).await, subject, "no longer works");

        // To nobody who can no longer sign in.
        let (mut leo, ..) = with_step(accounts, "leo@example.com", "editor").await;
        assert!(accounts.remove_second_step(leo.id).await.unwrap());
        leo = accounts.get(leo.id).await.unwrap();
        leo.active = false;
        assert_eq!(accounts.update(&leo).await.unwrap(), Saved::Yes);
        assert!(copy.sent(db).await.is_empty());

        // Without the table, it is turned off all the same.
        let (eva, _, codes) = with_step(accounts, "mia@example.com", "editor").await;
        app.set_cookie(accounts.start_session(&eva).await.unwrap());
        run(db, "DROP TABLE zingy_jobs").await;
        let off = change_it(&app, "off", &codes[0], PASSWORD).await;
        off.assert_status(200).assert_text("The second step is off");
        clean(db).await;
    }

    async fn encrypts_with_a_key(db: &Database) {
        let with = |key: &str| copy(db).second_step(SecondStep::optional().key(key));
        assert!(with("short").prepare().await.is_err());
        let key = "0123456789abcdef0123456789abcdef";
        let own = with(key);
        own.prepare().await.unwrap();
        // It was set up before having a key.
        let (_, secret, codes) = with_step(&optional(db), "ana@example.com", "editor").await;
        let plain = "zingy_second_steps WHERE secret LIKE 'plain:%'";
        assert_eq!(count(db, plain).await, 1);
        for _ in 0..2 {
            let app = new_app(&own);
            waits(&app, "ana@example.com").await;
            let right = code(db, &secret).await;
            send_code(&app, &right).await.assert_status(200);
            assert_eq!(count(db, plain).await, 0);
        }
        // With another one, or without it, only the recovery codes work.
        for (n, accounts) in [with(&key.replace('0', "1")), optional(db)]
            .iter()
            .enumerate()
        {
            let app = new_app(accounts);
            waits(&app, "ana@example.com").await;
            let right = code(db, &secret).await;
            send_code(&app, &right).await.assert_status(500);
            assert!(!is_in(&app).await);
            send_code(&app, &codes[n]).await.assert_status(200);
            assert!(is_in(&app).await);
        }
        clean(db).await;
    }
}
