-- Links to choose a password: one per user, and only their digest is stored.
CREATE TABLE password_links (
    user_id    INT PRIMARY KEY,
    digest     BINARY(32) NOT NULL UNIQUE,
    expires_at DATETIME(6) NOT NULL,
    INDEX ix_password_links_expires (expires_at),
    FOREIGN KEY (user_id) REFERENCES users (id) ON DELETE CASCADE
) ENGINE = InnoDB CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_as_ci;
