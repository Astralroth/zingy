CREATE TABLE users (
    id            INT IDENTITY PRIMARY KEY,
    name          NVARCHAR(160) NOT NULL,
    email         NVARCHAR(254) COLLATE Latin1_General_100_CI_AS NOT NULL UNIQUE,
    password_hash NVARCHAR(255) NOT NULL
);

-- Only a digest of each session is stored: it can't be used to sign in.
CREATE TABLE sessions (
    digest     BINARY(32) PRIMARY KEY,
    user_id    INT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    expires_at DATETIME2 NOT NULL
);
