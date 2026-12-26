-- Whoever does something that only one can do at a time locks its row. MySQL has no lock for a
-- whole table that is part of a transaction.
CREATE TABLE turns (
    name VARCHAR(20) PRIMARY KEY
) ENGINE = InnoDB CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_as_ci;
