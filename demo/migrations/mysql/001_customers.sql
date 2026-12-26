-- MySQL. Each `CREATE` is a migration of its own, because MySQL can't undo half of one.
--
-- In `utf8mb4_0900_as_ci`, upper and lower case are the same, but accents aren't. Lengths are in
-- characters, and an emoji is one.
CREATE TABLE customers (
    id        INT AUTO_INCREMENT PRIMARY KEY,
    name      VARCHAR(80) NOT NULL,
    email     VARCHAR(254) NOT NULL,
    -- What makes two emails the same. The rules to sort also skip invisible characters, and
    -- someone could pass for another person with one.
    email_key VARCHAR(254) COLLATE utf8mb4_0900_bin AS (LOWER(email)) STORED NOT NULL,
    active    BOOLEAN NOT NULL,
    -- Goes up with every change, to notice when two people edit the same one.
    version   INT NOT NULL DEFAULT 1,
    INDEX ix_customers_name (name, id),
    INDEX ix_customers_email (email_key)
) ENGINE = InnoDB CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_as_ci;
