-- Links to create the first account: each copy of the application writes its own in its log, and
-- any copy accepts them. Only their digest is stored.
CREATE TABLE setup_links (
    digest     BINARY(32) PRIMARY KEY,
    expires_at DATETIME(6) NOT NULL
) ENGINE = InnoDB CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_as_ci;
