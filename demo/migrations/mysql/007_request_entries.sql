-- Comments and changes of each request, which are never edited.
CREATE TABLE request_entries (
    id         INT AUTO_INCREMENT PRIMARY KEY,
    request_id INT NOT NULL,
    user_id    INT NOT NULL,
    comment    BOOLEAN NOT NULL,
    text       VARCHAR(4000) NOT NULL,
    created_at DATETIME(6) NOT NULL DEFAULT (UTC_TIMESTAMP(6)),
    INDEX ix_request_entries_request (request_id, id),
    FOREIGN KEY (request_id) REFERENCES requests (id),
    FOREIGN KEY (user_id) REFERENCES users (id)
) ENGINE = InnoDB CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_as_ci;
