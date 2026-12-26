-- Only a digest of each session is stored: it can't be used to sign in. Moments are always in
-- UTC, and don't depend on the time zone of the server or of the connection.
CREATE TABLE sessions (
    digest     BINARY(32) PRIMARY KEY,
    user_id    INT NOT NULL,
    expires_at DATETIME(6) NOT NULL,
    INDEX ix_sessions_user (user_id),
    INDEX ix_sessions_expires (expires_at),
    -- Apart: next to the column, MySQL reads it and ignores it.
    FOREIGN KEY (user_id) REFERENCES users (id) ON DELETE CASCADE
) ENGINE = InnoDB CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_as_ci;
