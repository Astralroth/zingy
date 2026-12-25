CREATE TABLE users (
    id            INT AUTO_INCREMENT PRIMARY KEY,
    name          VARCHAR(80) NOT NULL,
    email         VARCHAR(254) NOT NULL,
    email_key     VARCHAR(254) COLLATE utf8mb4_0900_bin AS (LOWER(email)) STORED NOT NULL,
    password_hash VARCHAR(255) NOT NULL,
    role          VARCHAR(20) NOT NULL CHECK (role IN ('viewer', 'editor', 'admin')),
    active        BOOLEAN NOT NULL DEFAULT TRUE,
    -- What they want emails about: changes in their requests, new ones and deadlines.
    emails        BOOLEAN NOT NULL DEFAULT TRUE,
    emails_new    BOOLEAN NOT NULL DEFAULT TRUE,
    emails_due    BOOLEAN NOT NULL DEFAULT TRUE,
    version       INT NOT NULL DEFAULT 1,
    UNIQUE INDEX uq_users_email (email_key)
) ENGINE = InnoDB CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_as_ci;
