-- Whoever already had an account created the application: they manage it.
ALTER TABLE users ADD
    role   NVARCHAR(20) NOT NULL
           CONSTRAINT df_users_role DEFAULT 'admin'
           CONSTRAINT ck_users_role CHECK (role IN ('viewer', 'editor', 'admin')),
    active BIT NOT NULL CONSTRAINT df_users_active DEFAULT 1;

-- From now on the role is always chosen.
ALTER TABLE users DROP CONSTRAINT df_users_role;

-- Links to choose a password: one per user, and only their digest is stored.
CREATE TABLE password_links (
    user_id    INT PRIMARY KEY REFERENCES users (id) ON DELETE CASCADE,
    digest     BINARY(32) NOT NULL UNIQUE,
    expires_at DATETIME2 NOT NULL
);
