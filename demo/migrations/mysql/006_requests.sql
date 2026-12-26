CREATE TABLE requests (
    id           INT AUTO_INCREMENT PRIMARY KEY,
    title        VARCHAR(120) NOT NULL,
    description  VARCHAR(2000) NOT NULL,
    status       VARCHAR(20) NOT NULL DEFAULT 'open'
                 CHECK (status IN ('open', 'in_progress', 'done', 'rejected')),
    created_by   INT NOT NULL,
    assigned_to  INT,
    created_at   DATETIME(6) NOT NULL DEFAULT (UTC_TIMESTAMP(6)),
    version      INT NOT NULL DEFAULT 1,
    -- From 1 (low) to 4 (urgent), so that it can be sorted.
    priority     INT NOT NULL DEFAULT 2 CHECK (priority BETWEEN 1 AND 4),
    category_id  INT,
    due          DATE,
    -- Date of the last reminder's deadline: if the deadline changes, there is another.
    reminded_for DATE,
    INDEX ix_requests_created_by (created_by, id),
    INDEX ix_requests_status (status, id),
    FOREIGN KEY (created_by) REFERENCES users (id),
    FOREIGN KEY (assigned_to) REFERENCES users (id),
    FOREIGN KEY (category_id) REFERENCES categories (id)
) ENGINE = InnoDB CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_as_ci;
