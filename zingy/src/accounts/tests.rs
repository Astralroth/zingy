use super::*;

#[test]
fn only_goes_to_its_own_addresses() {
    for url in ["/", "/orders?view=all#one", "/a//b"] {
        assert!(is_local(url), "{url}");
    }
    let long = format!("/{}", "a".repeat(1000));
    for url in [
        "",
        "orders",
        "//other.site",
        "/\\other.site",
        "/\t/other.site",
        "https://other.site",
        "javascript:alert(1)",
        "/café",
        &long,
    ] {
        assert!(!is_local(url), "{url:?}");
    }
}

#[test]
fn comes_back_to_the_page_it_was_in() {
    let url = |method: &str, url: &str, from: Option<&str>| {
        let mut request = Request::builder().method(method).uri(url);
        if let Some(from) = from {
            request = request
                .header("hx-request", "true")
                .header("hx-current-url", from);
        }
        login_url(&request.body(axum::body::Body::empty()).unwrap())
    };
    assert_eq!(url("GET", "/", None), "/login");
    let encoded = "/login?next=/orders%3Fq%3Da%26b%3D%25C3%25B1";
    assert_eq!(url("GET", "/orders?q=a&b=%C3%B1", None), encoded);
    // Some servers receive it whole.
    let whole = "https://example.com/orders?q=a&b=%C3%B1";
    assert_eq!(url("GET", whole, None), encoded);
    // A form that was sent can't be opened again.
    assert_eq!(url("POST", "/orders", None), "/login");
    let page = Some("https://example.com/orders/7");
    assert_eq!(url("POST", "/orders", page), "/login?next=/orders/7");
    let other = Some("https://example.com//other.site");
    assert_eq!(url("GET", "/orders", other), "/login");
}

#[test]
fn checks_what_the_application_gives_it() {
    let right = |name: &str, email: &str, role: &str| check_all(name, email, role).is_ok();
    assert!(right("Ñandú 🦤", "ana@example.com", "editor"));
    assert!(right(&"ñ".repeat(80), "ana@example.com", "editor"));
    assert!(!right(&"ñ".repeat(81), "ana@example.com", "editor"));
    assert!(!right("", "ana@example.com", "editor"));
    assert!(!right("Ana\0", "ana@example.com", "editor"));
    assert!(!right("Ana", "ana@example", "editor"));
    assert!(!right("Ana", "ana@example.com", " editor"));
    let error = check_all("Ana", " secret@example.com", "editor").unwrap_err();
    assert!(!error.to_string().contains("secret"));
}

#[cfg(feature = "testing")]
mod with_a_database {
    use super::*;
    use crate::{
        components::Tone,
        test_database::{self, count, run},
        testing::TestApp,
    };
    use axum::routing::{get, post};

    const PASSWORD: &str = "correct horse battery";
    const OTHER: &str = " another long one 🐎 ";

    #[cfg(feature = "postgres")]
    #[tokio::test]
    #[ignore = "needs PostgreSQL"]
    async fn postgres() {
        test_database::postgres("accounts", passes_everything).await;
    }

    #[cfg(feature = "mysql")]
    #[tokio::test]
    #[ignore = "needs MySQL"]
    async fn mysql() {
        test_database::mysql("accounts", passes_everything).await;
    }

    #[cfg(feature = "sqlserver")]
    #[tokio::test]
    #[ignore = "needs SQL Server"]
    async fn sql_server() {
        test_database::sql_server("accounts", passes_everything).await;
    }

    async fn passes_everything(db: Database) {
        let accounts = copy(&db);
        accounts.prepare().await.unwrap();
        accounts.prepare().await.unwrap();
        creates_the_first_one_with_the_link(&db).await;
        creates_only_one_first(&db).await;
        gives_one_link_at_a_time(&db).await;
        signs_in_and_out(&db).await;
        limits_the_attempts(&db).await;
        chooses_a_password_with_a_link(&db).await;
        keeps_the_link_until_it_is_used(&db).await;
        changes_the_password(&db).await;
        closes_the_other_sessions(&db).await;
        lets_only_some_roles(&db).await;
        does_not_repeat_emails(&db).await;
        saves_what_changes(&db).await;
        always_leaves_a_manager(&db).await;
        leaves_a_manager_who_can_enter(&db).await;
        forgets_what_has_expired(&db).await;
        a_sign_in_loses_against_a_change(&db).await;
    }

    /// A copy of the application, with its own limits.
    fn copy(db: &Database) -> Accounts {
        let site = Site::new("Tasks").link("Private link", "/");
        Accounts::new(db.clone(), site, "https://tasks.example.com/").adapt(|site, me| {
            if me.role == "admin" {
                site.link("The settings", "/settings")
            } else {
                site
            }
        })
    }

    fn app(accounts: &Accounts) -> TestApp {
        let own = Router::new()
            .route("/", get(async |me: Account| me.name))
            .route("/orders", get(async || "the orders"))
            .route("/orders", post(async || "saved"));
        let admin = Router::new().route("/settings", get(async || "the settings"));
        let own = accounts.protect(own.merge(accounts.only(["admin"], admin)));
        let alone = Router::new().route("/reports", get(async || "the reports"));
        let alone = accounts.only(["admin", "editor"], alone);
        let public = Router::new().route("/unprotected", get(async |me: Account| me.name));
        let nested = Router::new().route("/users", get(async || "the users"));
        let nested = Router::new().nest("/admin", accounts.only(["admin"], nested));
        let own = own.merge(alone).merge(public).merge(nested);
        TestApp::new(own.merge(accounts.routes()))
    }

    /// Without the address, which is another in the tests.
    fn path(link: &str) -> &str {
        link.strip_prefix("https://tasks.example.com").unwrap()
    }

    fn token(link: &str) -> &str {
        link.split_once("token=").unwrap().1
    }

    /// An account with a password.
    async fn someone(accounts: &Accounts, email: &str, role: &str) -> Account {
        let account = accounts.create("Ana", email, role).await.unwrap().unwrap();
        let hash = hash_password(PASSWORD.into()).await.unwrap();
        let saved = store::set_password(&accounts.0.db, &account, &hash, None).await;
        saved.unwrap().unwrap()
    }

    async fn enter(app: &TestApp, email: &str, password: &str) -> u16 {
        let form = [("email", email), ("password", password)];
        app.post("/login").hx().form(form).await.status()
    }

    async fn is_in(app: &TestApp) -> bool {
        app.get("/orders").await.status() == 200
    }

    async fn creates_the_first_one_with_the_link(db: &Database) {
        let accounts = copy(db);
        let app = app(&accounts);
        let empty = app.get("/login").await;
        empty
            .assert_status(200)
            .assert_text("There are no accounts");
        let old = accounts.setup_link().await.unwrap().unwrap();
        let link = accounts.setup_link().await.unwrap().unwrap();
        for wrong in ["/setup", "/setup?token=", path(&old)] {
            app.get(wrong).await.assert_status(404);
        }
        let page = app.get(path(&link)).await;
        page.assert_status(200)
            .assert_header("cache-control", "no-store")
            .assert_no_text("Private link");

        let send = |token: &str, email: &str, repeat: &str| {
            app.post("/setup").hx().form([
                ("token", token),
                ("name", "Ana Ñandú"),
                ("email", email),
                ("password", PASSWORD),
                ("repeat", repeat),
            ])
        };
        let new = token(&link);
        send(token(&old), "ana@example.com", PASSWORD)
            .await
            .assert_status(404);
        let wrong = send(new, "ana@example.com", "other").await;
        wrong.assert_status(422).assert_text("don't match");
        wrong.assert_no_html(PASSWORD);
        // Pressed twice, or by two people.
        let (one, two) = tokio::join!(
            async { send(new, "Ana@Example.com", PASSWORD).await },
            async { send(new, "Ana@Example.com", PASSWORD).await },
        );
        let mut both = [one.status(), two.status()];
        both.sort_unstable();
        assert_eq!(both, [200, 404]);
        app.get("/").await.assert_text("Ana Ñandú");

        assert!(accounts.setup_link().await.unwrap().is_none());
        app.get(path(&link)).await.assert_status(404);
        let all = accounts.list().await.unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!((all[0].role.as_str(), all[0].active), ("admin", true));
        // Another copy that had looked just before.
        let digest = hex("late");
        store::create_setup(db, &digest, LINK).await.unwrap();
        app.get("/setup?token=late").await.assert_status(404);
        let late = ["Eva", "eva@example.com", "admin", "hash"];
        assert!(!store::create_first(db, &digest, late).await.unwrap());
        clean(db).await;
    }

    /// Two people with the same link, each with their email.
    async fn creates_only_one_first(db: &Database) {
        let digest = hex("one");
        for round in 0..15 {
            store::create_setup(db, &digest, LINK).await.unwrap();
            let create = |email: &'static str| {
                let (db, digest) = (db.clone(), digest.clone());
                let values = ["Ana", email, "admin", "hash"];
                tokio::spawn(async move { store::create_first(&db, &digest, values).await })
            };
            let (one, two) = tokio::join!(create("ana@example.com"), create("eva@example.com"));
            let both = [one.unwrap().unwrap(), two.unwrap().unwrap()];
            assert!(both[0] != both[1], "{round}: {both:?}");
            assert_eq!(count(db, "zingy_accounts").await, 1);
            clean(db).await;
        }
    }

    async fn clean(db: &Database) {
        for table in ["zingy_sessions", "zingy_account_links", "zingy_accounts"] {
            run(db, &format!("DELETE FROM {table}")).await;
        }
    }

    async fn gives_one_link_at_a_time(db: &Database) {
        let accounts = copy(db);
        let all = (0..8).map(|_| {
            let accounts = accounts.clone();
            tokio::spawn(async move { accounts.setup_link().await })
        });
        for link in all.collect::<Vec<_>>() {
            link.await.unwrap().unwrap().unwrap();
        }
        assert_eq!(count(db, "zingy_account_links").await, 1);
        clean(db).await;
    }

    async fn signs_in_and_out(db: &Database) {
        let accounts = copy(db);
        let app = app(&accounts);
        let ana = someone(&accounts, "Ana@example.com", "editor").await;
        app.get("/orders?view=all")
            .await
            .assert_redirect("/login?next=/orders%3Fview%3Dall");
        app.get("/orders").hx().await.assert_redirect("/login");
        app.get("/unprotected").await.assert_status(500);
        app.get("/nowhere").await.assert_status(404);

        for (email, password) in [
            ("ana@example.com", "wrong"),
            ("eva@example.com", PASSWORD),
            ("ana@example.com", ""),
        ] {
            assert_eq!(enter(&app, email, password).await, 422);
        }
        assert!(!is_in(&app).await);

        let form = |next: &'static str| {
            [
                ("next", next),
                ("email", " ANA@example.com "),
                ("password", PASSWORD),
            ]
        };
        let entered = app.post("/login").hx().form(form("/orders?view=all")).await;
        entered.assert_redirect("/orders?view=all");
        let cookie = entered.header("set-cookie").unwrap().to_owned();
        for part in ["__Host-session=", "HttpOnly", "Secure", "SameSite=Lax"] {
            assert!(cookie.contains(part), "{cookie}");
        }
        let private = app.get("/orders").await;
        private
            .assert_text("the orders")
            .assert_header("cache-control", "no-store");
        let page = app.get("/account").await;
        page.assert_text("Sign out").assert_text("Ana@example.com");
        // The database doesn't have the secret of the cookie.
        let secret = cookie.split(['=', ';']).nth(1).unwrap();
        let kept = |digest: &str| format!("zingy_sessions WHERE digest = '{digest}'");
        assert_eq!(count(db, &kept(secret)).await, 0);
        assert_eq!(count(db, &kept(&hex(secret))).await, 1);

        app.post("/logout").hx().await.assert_redirect("/login");
        assert!(!is_in(&app).await);
        // Nor with a copy of the cookie.
        app.set_cookie(&cookie);
        assert!(!is_in(&app).await);
        let elsewhere = app.post("/login").hx().form(form("//other.site")).await;
        elsewhere.assert_redirect("/");

        // Without an account, a session that another service has opened.
        let other = app.another_person();
        other.set_cookie(accounts.start_session(&ana).await.unwrap());
        assert!(is_in(&other).await);
        clean(db).await;
    }

    async fn limits_the_attempts(db: &Database) {
        let accounts = copy(db);
        let app = app(&accounts);
        someone(&accounts, "ana@example.com", "editor").await;
        for _ in 0..10 {
            assert_eq!(enter(&app, "ana@example.com", "wrong").await, 422);
        }
        // Not even with the right one.
        assert_eq!(enter(&app, "ANA@example.com", PASSWORD).await, 429);
        clean(db).await;
    }

    async fn chooses_a_password_with_a_link(db: &Database) {
        let accounts = copy(db);
        let app = app(&accounts);
        let new = accounts.create("Eva", "eva@example.com", "editor").await;
        let eva = new.unwrap().unwrap();
        // Without a password, nobody enters.
        assert_eq!(enter(&app, "eva@example.com", "").await, 422);
        assert_eq!(enter(&app, "eva@example.com", PASSWORD).await, 422);
        let old = accounts.password_link(eva.id).await.unwrap();
        let link = accounts.password_link(eva.id).await.unwrap();
        app.get(path(&old)).await.assert_status(404);
        let page = app.get(path(&link)).await;
        page.assert_status(200).assert_text("eva@example.com");

        let send = |password: &str| {
            app.post("/password").hx().form([
                ("token", token(&link)),
                ("password", password),
                ("repeat", password),
            ])
        };
        send("short").await.assert_status(422);
        let (one, two) = tokio::join!(async { send(OTHER).await }, async { send(OTHER).await });
        let entered = [&one, &two].map(|answer| answer.redirect() == Some("/"));
        assert!(entered[0] != entered[1], "{one:?} {two:?}");
        assert!(is_in(&app).await);
        app.get(path(&link)).await.assert_status(404);
        let app = app.another_person();
        // The spaces are part of it.
        assert_eq!(enter(&app, "eva@example.com", OTHER.trim()).await, 422);
        assert_eq!(enter(&app, "eva@example.com", OTHER).await, 200);

        // Sent to an email with a mistake, that someone corrects.
        let link = accounts.password_link(eva.id).await.unwrap();
        let mut eva = accounts.get(eva.id).await.unwrap();
        eva.email = "eva.rojas@example.com".into();
        assert_eq!(accounts.update(&eva).await.unwrap(), Saved::Yes);
        app.get(path(&link)).await.assert_status(404);
        assert!(is_in(&app).await);

        assert!(matches!(
            accounts.password_link(-1).await,
            Err(WebError::NotFound)
        ));
        clean(db).await;
    }

    async fn keeps_the_link_until_it_is_used(db: &Database) {
        let accounts = copy(db);
        let ana = someone(&accounts, "ana@example.com", "editor").await;
        let link = accounts.password_link(ana.id).await.unwrap();
        let digest = hex(token(&link));
        // Its sessions were closed while they were writing the password.
        let now = store::close_sessions(db, &ana).await.unwrap().unwrap();
        let used = store::set_password(db, &ana, "hash", Some(&digest)).await;
        assert!(used.unwrap().is_none());
        assert!(store::link_account(db, &digest).await.unwrap().is_some());
        // Without the right link, the password stays.
        let used = store::set_password(db, &now, "hash", Some("another")).await;
        assert!(used.unwrap().is_none());
        let app = app(&accounts);
        assert_eq!(enter(&app, "ana@example.com", PASSWORD).await, 200);
        let used = store::set_password(db, &now, "hash", Some(&digest)).await;
        assert!(used.unwrap().is_some());

        // Deactivated just before the link was kept.
        let mut ana = accounts.get(ana.id).await.unwrap();
        ana.active = false;
        accounts.update(&ana).await.unwrap();
        let late = store::create_password_link(db, ana.id, &digest, LINK).await;
        assert!(!late.unwrap());
        assert_eq!(count(db, "zingy_account_links").await, 0);
        clean(db).await;
    }

    async fn changes_the_password(db: &Database) {
        let accounts = copy(db);
        let app = app(&accounts);
        let phone = app.another_person();
        let ana = someone(&accounts, "ana@example.com", "editor").await;
        for app in [&app, &phone] {
            assert_eq!(enter(app, "ana@example.com", PASSWORD).await, 200);
        }
        let link = accounts.password_link(ana.id).await.unwrap();
        let send = |current: &str| {
            app.post("/account").hx().form([
                ("current", current),
                ("password", OTHER),
                ("repeat", OTHER),
            ])
        };
        send("wrong")
            .await
            .assert_status(422)
            .assert_text("not your current password");
        assert!(is_in(&phone).await);
        send(PASSWORD)
            .await
            .assert_status(200)
            .assert_toast(Tone::Success, "Your password was changed.");
        assert!(is_in(&app).await && !is_in(&phone).await);
        app.get(path(&link)).await.assert_status(404);
        assert_eq!(enter(&phone, "ana@example.com", PASSWORD).await, 422);
        assert_eq!(enter(&phone, "ana@example.com", OTHER).await, 200);
        for _ in 0..10 {
            send("wrong").await.assert_status(422);
        }
        send(OTHER).await.assert_status(429);
        clean(db).await;
    }

    async fn closes_the_other_sessions(db: &Database) {
        let accounts = copy(db);
        let app = app(&accounts);
        let (phone, eva) = (app.another_person(), app.another_person());
        someone(&accounts, "ana@example.com", "editor").await;
        someone(&accounts, "eva@example.com", "editor").await;
        assert_eq!(enter(&eva, "eva@example.com", PASSWORD).await, 200);
        assert_eq!(enter(&app, "ana@example.com", PASSWORD).await, 200);
        app.get("/account").await.assert_text("anywhere else");
        assert_eq!(enter(&phone, "ana@example.com", PASSWORD).await, 200);
        app.get("/account")
            .await
            .assert_text("another session open");
        // Signing in again in the same browser doesn't leave the previous one open.
        assert_eq!(enter(&app, "ana@example.com", PASSWORD).await, 200);
        assert_eq!(count(db, "zingy_sessions").await, 3);
        let closed = app.post("/account/sessions").hx().await;
        closed.assert_status(200).assert_text("anywhere else");
        assert!(is_in(&app).await && !is_in(&phone).await && is_in(&eva).await);
        app.get("/account").await.assert_text("anywhere else");
        clean(db).await;
    }

    async fn lets_only_some_roles(db: &Database) {
        let accounts = copy(db);
        let app = app(&accounts);
        for (role, settings, reports) in [
            ("admin", 200, 200),
            ("editor", 403, 200),
            ("viewer", 403, 403),
        ] {
            let person = app.another_person();
            person
                .get("/settings")
                .await
                .assert_redirect("/login?next=/settings");
            person
                .get("/reports")
                .await
                .assert_redirect("/login?next=/reports");
            person
                .get("/admin/users?a=1")
                .await
                .assert_redirect("/login?next=/admin/users%3Fa%3D1");
            let account = someone(&accounts, &format!("{role}@example.com"), role).await;
            person.set_cookie(accounts.start_session(&account).await.unwrap());
            person.get("/settings").await.assert_status(settings);
            person.get("/reports").await.assert_status(reports);
            let page = person.get("/account").await;
            page.assert_text("Private link");
            assert_eq!(page.body().contains("The settings"), role == "admin");
        }
        clean(db).await;
    }

    async fn does_not_repeat_emails(db: &Database) {
        let accounts = copy(db);
        let ana = someone(&accounts, "ñandú@example.com", "editor").await;
        for same in ["ñandú@example.com", "ÑANDÚ@Example.com"] {
            assert!(
                accounts
                    .create("Eva", same, "editor")
                    .await
                    .unwrap()
                    .is_none()
            );
        }
        // Another one, though some databases would say that it is the same.
        let other = accounts
            .create("Eva 🦤", "nandu@example.com", "viewer")
            .await;
        let mut other = other.unwrap().unwrap();
        assert_eq!(other.name, "Eva 🦤");
        other.email = "Ñandú@example.com".into();
        assert_eq!(accounts.update(&other).await.unwrap(), Saved::EmailTaken);
        // Only the capitals of the same person.
        let mut ana = accounts.get(ana.id).await.unwrap();
        ana.email = "Ñandú@example.com".into();
        assert_eq!(accounts.update(&ana).await.unwrap(), Saved::Yes);

        let all = (0..6).map(|_| {
            let accounts = accounts.clone();
            tokio::spawn(async move { accounts.create("Leo", "leo@example.com", "viewer").await })
        });
        let mut created = 0;
        for one in all.collect::<Vec<_>>() {
            created += usize::from(one.await.unwrap().unwrap().is_some());
        }
        assert_eq!(created, 1);
        clean(db).await;
    }

    async fn saves_what_changes(db: &Database) {
        let accounts = copy(db);
        let app = app(&accounts);
        let ana = someone(&accounts, "ana@example.com", "viewer").await;
        app.set_cookie(accounts.start_session(&ana).await.unwrap());
        let mut new = accounts.get(ana.id).await.unwrap();
        (new.name, new.role) = ("Ana Rojas".into(), "admin".into());
        assert_eq!(accounts.update(&new).await.unwrap(), Saved::Yes);
        // At once, without signing in again.
        app.get("/").await.assert_text("Ana Rojas");
        app.get("/settings").await.assert_status(200);
        assert_eq!(accounts.update(&new).await.unwrap(), Saved::Outdated);

        someone(&accounts, "eva@example.com", "admin").await;
        let mut new = accounts.get(ana.id).await.unwrap();
        new.active = false;
        assert_eq!(accounts.update(&new).await.unwrap(), Saved::Yes);
        assert!(!is_in(&app).await);
        assert_eq!(enter(&app, "ana@example.com", PASSWORD).await, 422);
        let refused = accounts.start_session(&new).await;
        assert!(matches!(refused, Err(WebError::Forbidden)));
        let refused = accounts.password_link(ana.id).await;
        assert!(matches!(refused, Err(WebError::NotFound)));
        // Its old session doesn't come back.
        let mut new = accounts.get(ana.id).await.unwrap();
        new.active = true;
        assert_eq!(accounts.update(&new).await.unwrap(), Saved::Yes);
        assert!(!is_in(&app).await);
        assert_eq!(enter(&app, "ana@example.com", PASSWORD).await, 200);

        new.id = -1;
        assert!(matches!(
            accounts.update(&new).await,
            Err(WebError::NotFound)
        ));
        clean(db).await;
    }

    async fn always_leaves_a_manager(db: &Database) {
        let accounts = copy(db);
        for round in 0..5 {
            let ana = someone(&accounts, "ana@example.com", "admin").await;
            let eva = someone(&accounts, "eva@example.com", "admin").await;
            // Each one takes it from the other, at once.
            let less = |mut account: Account| {
                let accounts = accounts.clone();
                account.role = "viewer".into();
                tokio::spawn(async move { accounts.update(&account).await.unwrap() })
            };
            let (one, two) = tokio::join!(less(ana), less(eva));
            let both = [one.unwrap(), two.unwrap()];
            assert!(
                both.contains(&Saved::Yes) && both.contains(&Saved::LastManager),
                "{round}: {both:?}"
            );
            let all = accounts.list().await.unwrap();
            let mut last = all.into_iter().find(|a| a.role == "admin").unwrap();
            last.active = false;
            let saved = accounts.update(&last).await.unwrap();
            assert_eq!(saved, Saved::LastManager);
            // Anything else can change.
            (last.active, last.name) = (true, "Other".into());
            assert_eq!(accounts.update(&last).await.unwrap(), Saved::Yes);
            clean(db).await;
        }
    }

    async fn leaves_a_manager_who_can_enter(db: &Database) {
        let accounts = copy(db);
        let new = accounts.create("Eva", "eva@example.com", "admin").await;
        let eva = new.unwrap().unwrap();
        let ana = someone(&accounts, "ana@example.com", "admin").await;
        let mut less = accounts.get(ana.id).await.unwrap();
        less.active = false;
        // Eva was invited, and hasn't chosen a password.
        assert_eq!(accounts.update(&less).await.unwrap(), Saved::LastManager);
        let set = store::set_password(db, &eva, "hash", None).await;
        assert!(set.unwrap().is_some());
        assert_eq!(accounts.update(&less).await.unwrap(), Saved::Yes);
        clean(db).await;
        // Where nobody has one, because another service signs them in.
        let mut all = Vec::new();
        for email in ["ana@example.com", "eva@example.com"] {
            let new = accounts.create("Ana", email, "admin").await;
            all.push(new.unwrap().unwrap());
        }
        for (account, saved) in all.iter_mut().zip([Saved::Yes, Saved::LastManager]) {
            account.active = false;
            assert_eq!(accounts.update(account).await.unwrap(), saved);
        }
        clean(db).await;
    }

    async fn forgets_what_has_expired(db: &Database) {
        let accounts = copy(db);
        let app = app(&accounts);
        let ana = someone(&accounts, "ana@example.com", "editor").await;
        let link = accounts.password_link(ana.id).await.unwrap();
        app.set_cookie(accounts.start_session(&ana).await.unwrap());
        assert!(is_in(&app).await);
        run(db, "UPDATE zingy_sessions SET expires_at = 1").await;
        run(db, "UPDATE zingy_account_links SET expires_at = 1").await;
        assert!(!is_in(&app).await);
        app.get(path(&link)).await.assert_status(404);
        let hash = hex(token(&link));
        let used = store::set_password(db, &ana, "hash", Some(&hash)).await;
        assert!(used.unwrap().is_none());
        accounts.start_session(&ana).await.unwrap();
        assert_eq!(count(db, "zingy_sessions").await, 1);
        let brief = copy(db).session(Duration::from_millis(300));
        app.set_cookie(brief.start_session(&ana).await.unwrap());
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(!is_in(&app).await);
        clean(db).await;
    }

    /// Someone checks the old password while it is being changed.
    async fn a_sign_in_loses_against_a_change(db: &Database) {
        let accounts = copy(db);
        let before = someone(&accounts, "ana@example.com", "editor").await;
        let changed = store::set_password(db, &before, "other", None)
            .await
            .unwrap();
        assert!(matches!(
            accounts.start_session(&before).await,
            Err(WebError::Forbidden)
        ));
        assert!(
            store::set_password(db, &before, "third", None)
                .await
                .unwrap()
                .is_none()
        );
        accounts.start_session(&changed.unwrap()).await.unwrap();
        clean(db).await;
    }
}
