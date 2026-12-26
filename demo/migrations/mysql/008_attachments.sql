-- Files of each request. They live here so that backups include them.
CREATE TABLE attachments (
    id         INT AUTO_INCREMENT PRIMARY KEY,
    request_id INT NOT NULL,
    user_id    INT NOT NULL,
    name       VARCHAR(200) NOT NULL,
    size       INT NOT NULL,
    content    LONGBLOB NOT NULL,
    created_at DATETIME(6) NOT NULL DEFAULT (UTC_TIMESTAMP(6)),
    INDEX ix_attachments_request (request_id, id),
    FOREIGN KEY (request_id) REFERENCES requests (id),
    FOREIGN KEY (user_id) REFERENCES users (id)
) ENGINE = InnoDB CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_as_ci;
