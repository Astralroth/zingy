//! The tables of the second step. As with the passwords, what changes it raises the `epoch` of
//! the account, which closes its sessions in the same transaction.

use crate::{
    Database, WebError,
    accounts::{
        Account,
        store::{COLUMNS, accounts, again, next_epoch, rows},
    },
    statements::{
        Open,
        Value::{Number, Text},
        change, millis,
    },
};
use std::{collections::HashSet, time::Duration};

pub(super) struct Kept {
    pub secret: String,
    /// The one of the last code that was used.
    pub last_step: i64,
    /// Of the clock of the database: every copy of the application has the same one.
    pub now: i64,
}

pub(super) async fn find(db: &Database, account: i64) -> Result<Option<Kept>, WebError> {
    let sql = "SELECT secret, last_step, {now} AS moment FROM zingy_second_steps
               WHERE account_id = @P1";
    let rows = rows(db, sql, &[Number(account)]).await?;
    let kept = rows.first().map(|row| {
        Ok(Kept {
            secret: row.text("secret")?,
            last_step: row.number("last_step")?,
            now: row.number("moment")?,
        })
    });
    kept.transpose().map_err(WebError::Internal)
}

pub(super) async fn now(db: &Database) -> Result<i64, WebError> {
    let rows = rows(db, "SELECT {now} AS moment", &[]).await?;
    let row = rows.first().ok_or_else(|| "it doesn't say the time".into());
    row.and_then(|row| row.number("moment"))
        .map_err(WebError::Internal)
}

/// The ids of the accounts that have one.
pub(in crate::accounts) async fn all(db: &Database) -> Result<HashSet<i64>, WebError> {
    let rows = rows(db, "SELECT account_id FROM zingy_second_steps", &[]).await?;
    let ids: Result<_, _> = rows.iter().map(|row| row.number("account_id")).collect();
    ids.map_err(WebError::Internal)
}

/// Turns it on, and closes every session. `None` if the account already had one, or changed
/// meanwhile.
pub(super) async fn turn_on(
    db: &Database,
    account: &Account,
    secret: &str,
    step: i64,
    digests: &[String],
) -> Result<Option<Account>, WebError> {
    again(|| {
        Box::pin(async move {
            let mut transaction = Open::begin(db).await?;
            if !raise_epoch(&mut transaction, account).await? {
                return Ok(None);
            }
            // Nobody else is doing it: they wait for the account.
            let sql = "INSERT INTO zingy_second_steps (account_id, secret, last_step)
                       SELECT @P1, @P2, @P3 FROM (SELECT 1 AS one) o WHERE NOT EXISTS
                           (SELECT 1 FROM zingy_second_steps WHERE account_id = @P4)";
            let id = Number(account.id);
            let values = [id, Text(secret), Number(step), id];
            let created = transaction.connection().change(sql, &values).await;
            if created.map_err(WebError::Internal)? == 0 {
                return Ok(None);
            }
            put_codes(&mut transaction, account.id, digests).await?;
            transaction.commit().await?;
            Ok(next_epoch(account, 1))
        })
    })
    .await
}

/// Turns it off, and closes every session. `None` as in [`turn_on`].
pub(super) async fn turn_off(
    db: &Database,
    account: &Account,
) -> Result<Option<Account>, WebError> {
    again(|| {
        Box::pin(async move {
            let mut transaction = Open::begin(db).await?;
            if !raise_epoch(&mut transaction, account).await?
                || !delete(&mut transaction, account.id).await?
            {
                return Ok(None);
            }
            transaction.commit().await?;
            Ok(next_epoch(account, 1))
        })
    })
    .await
}

/// The same for whoever manages the accounts, also with one that isn't active. `false` if it had
/// none.
pub(in crate::accounts) async fn remove(db: &Database, account: i64) -> Result<bool, WebError> {
    again(|| {
        Box::pin(async move {
            let mut transaction = Open::begin(db).await?;
            let sql = "UPDATE zingy_accounts SET epoch = epoch + 1 WHERE id = @P1";
            let values = [Number(account)];
            let changed = transaction.connection().change(sql, &values).await;
            if changed.map_err(WebError::Internal)? == 0 {
                return Err(WebError::NotFound);
            }
            if !delete(&mut transaction, account).await? {
                return Ok(false);
            }
            transaction.commit().await?;
            Ok(true)
        })
    })
    .await
}

/// `false` if the account has changed. Until the transaction ends, whoever changes it waits.
async fn raise_epoch(transaction: &mut Open, account: &Account) -> Result<bool, WebError> {
    let sql = "UPDATE zingy_accounts SET epoch = epoch + 1
               WHERE id = @P1 AND epoch = @P2 AND active = 1";
    let values = [Number(account.id), Number(account.epoch)];
    let changed = transaction.connection().change(sql, &values).await;
    Ok(changed.map_err(WebError::Internal)? > 0)
}

async fn delete(transaction: &mut Open, account: i64) -> Result<bool, WebError> {
    put_codes(transaction, account, &[]).await?;
    let sql = "DELETE FROM zingy_second_steps WHERE account_id = @P1";
    let values = [Number(account)];
    let deleted = transaction.connection().change(sql, &values).await;
    Ok(deleted.map_err(WebError::Internal)? > 0)
}

/// Leaves these recovery codes instead of the ones there were.
async fn put_codes(
    transaction: &mut Open,
    account: i64,
    digests: &[String],
) -> Result<(), WebError> {
    let sql = "DELETE FROM zingy_recovery_codes WHERE account_id = @P1";
    let values = [Number(account)];
    let deleted = transaction.connection().change(sql, &values).await;
    deleted.map_err(WebError::Internal)?;
    let sql = "INSERT INTO zingy_recovery_codes (account_id, digest) VALUES (@P1, @P2)";
    for digest in digests {
        let values = [Number(account), Text(digest)];
        let added = transaction.connection().change(sql, &values).await;
        added.map_err(WebError::Internal)?;
    }
    Ok(())
}

/// Replaces the recovery codes. `false` if the account changed meanwhile, or has no second step.
pub(super) async fn new_codes(
    db: &Database,
    account: &Account,
    digests: &[String],
) -> Result<bool, WebError> {
    again(|| {
        Box::pin(async move {
            let mut transaction = Open::begin(db).await?;
            let lock = "UPDATE zingy_accounts SET active = active
                        WHERE id = @P1 AND epoch = @P2 AND active = 1 AND EXISTS
                            (SELECT 1 FROM zingy_second_steps WHERE account_id = @P3)";
            let id = Number(account.id);
            let values = [id, Number(account.epoch), id];
            let locked = transaction.connection().change(lock, &values).await;
            if locked.map_err(WebError::Internal)? == 0 {
                return Ok(false);
            }
            put_codes(&mut transaction, account.id, digests).await?;
            transaction.commit().await?;
            Ok(true)
        })
    })
    .await
}

/// Takes note of a code, in one statement: if it is sent twice at once, only one works. `kept`
/// is the secret as it was, and `secret`, as it stays: only its encryption can change.
pub(super) async fn use_step(
    db: &Database,
    account: i64,
    [kept, secret]: [&str; 2],
    step: i64,
) -> Result<bool, WebError> {
    let sql = "UPDATE zingy_second_steps SET last_step = @P1, secret = @P2
               WHERE account_id = @P3 AND secret = @P4 AND last_step < @P5";
    let (step, account) = (Number(step), Number(account));
    let values = [step, Text(secret), account, Text(kept), step];
    Ok(change(db, sql, &values).await? > 0)
}

/// `false` if there is no such code: each one is deleted when it is used.
pub(super) async fn use_recovery(
    db: &Database,
    account: i64,
    digest: &str,
) -> Result<bool, WebError> {
    let sql = "DELETE FROM zingy_recovery_codes WHERE account_id = @P1 AND digest = @P2";
    Ok(change(db, sql, &[Number(account), Text(digest)]).await? > 0)
}

pub(super) async fn count_codes(db: &Database, account: i64) -> Result<usize, WebError> {
    let sql = "SELECT account_id FROM zingy_recovery_codes WHERE account_id = @P1";
    Ok(rows(db, sql, &[Number(account)]).await?.len())
}

/// Begins to wait for the code. `false` if the account has changed since it was read.
pub(super) async fn begin(
    db: &Database,
    digest: &str,
    account: &Account,
    duration: Duration,
) -> Result<bool, WebError> {
    let sql = "INSERT INTO zingy_sign_ins (digest, account_id, epoch, expires_at)
               SELECT @P1, id, epoch, {now} + @P2 FROM zingy_accounts
               WHERE id = @P3 AND epoch = @P4 AND active = 1";
    let values = [
        Text(digest),
        Number(millis(duration)),
        Number(account.id),
        Number(account.epoch),
    ];
    let created = change(db, sql, &values).await? > 0;
    let clean = "DELETE FROM zingy_sign_ins WHERE expires_at <= {now}";
    if let Err(error) = change(db, clean, &[]).await {
        // The next one that signs in tries again.
        tracing::warn!("the sign-ins that have expired can't be deleted: {error}");
    }
    Ok(created)
}

/// The account whose code is being waited for.
pub(super) async fn waiting(db: &Database, digest: &str) -> Result<Option<Account>, WebError> {
    let sql = format!(
        "SELECT {COLUMNS} FROM zingy_sign_ins i JOIN zingy_accounts a ON a.id = i.account_id
         WHERE i.digest = @P1 AND i.expires_at > {{now}} AND i.epoch = a.epoch AND a.active = 1"
    );
    Ok(accounts(&rows(db, &sql, &[Text(digest)]).await?)?.pop())
}

/// `false` if it had already ended: it only opens one session.
pub(super) async fn end(db: &Database, digest: &str) -> Result<bool, WebError> {
    let sql = "DELETE FROM zingy_sign_ins WHERE digest = @P1 AND expires_at > {now}";
    Ok(change(db, sql, &[Text(digest)]).await? > 0)
}
