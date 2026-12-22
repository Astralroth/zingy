-- Files of each request. They live here so that backups include them.
CREATE TABLE attachments (
    id         INT IDENTITY PRIMARY KEY,
    request_id INT NOT NULL REFERENCES requests (id),
    user_id    INT NOT NULL REFERENCES users (id),
    -- 200 characters: some, such as emoji, take two units.
    name       NVARCHAR(400) NOT NULL,
    size       INT NOT NULL,
    content    VARBINARY(MAX) NOT NULL,
    created_at DATETIME2 NOT NULL DEFAULT SYSUTCDATETIME()
);

CREATE INDEX ix_attachments_request ON attachments (request_id, id);
