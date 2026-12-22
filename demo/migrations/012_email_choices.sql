-- What each person wants emails about. The column they already had is now only for the
-- changes in their requests, and what they chose applies to everything.
ALTER TABLE users ADD
    emails_new BIT NOT NULL CONSTRAINT df_users_emails_new DEFAULT 1,
    emails_due BIT NOT NULL CONSTRAINT df_users_emails_due DEFAULT 1;

-- Apart, because the columns don't exist yet when all this is read.
EXEC (N'UPDATE users SET emails_new = emails, emails_due = emails');
