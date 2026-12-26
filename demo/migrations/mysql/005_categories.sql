-- They are deactivated instead of deleted, so that old requests keep theirs.
CREATE TABLE categories (
    id     INT AUTO_INCREMENT PRIMARY KEY,
    name   VARCHAR(50) NOT NULL UNIQUE,
    active BOOLEAN NOT NULL DEFAULT TRUE
) ENGINE = InnoDB CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_as_ci;
