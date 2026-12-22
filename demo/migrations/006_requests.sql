-- What people ask for. Lengths are twice the characters allowed: some, such as
-- emoji, take two units.
CREATE TABLE requests (
    id          INT IDENTITY PRIMARY KEY,
    title       NVARCHAR(240)  COLLATE Latin1_General_100_CI_AS NOT NULL,
    description NVARCHAR(4000) COLLATE Latin1_General_100_CI_AS NOT NULL,
    status      NVARCHAR(20) NOT NULL DEFAULT 'open'
                CHECK (status IN ('open', 'in_progress', 'done', 'rejected')),
    created_by  INT NOT NULL REFERENCES users (id),
    assigned_to INT REFERENCES users (id),
    created_at  DATETIME2 NOT NULL DEFAULT SYSUTCDATETIME(),
    -- Goes up with every change, to notice when two people handle the same one.
    version     INT NOT NULL DEFAULT 1
);

CREATE INDEX ix_requests_created_by ON requests (created_by, id);
CREATE INDEX ix_requests_status ON requests (status, id);

-- Comments and changes of each request, which are never edited.
CREATE TABLE request_entries (
    id         INT IDENTITY PRIMARY KEY,
    request_id INT NOT NULL REFERENCES requests (id),
    user_id    INT NOT NULL REFERENCES users (id),
    comment    BIT NOT NULL,
    text       NVARCHAR(4000) NOT NULL,
    created_at DATETIME2 NOT NULL DEFAULT SYSUTCDATETIME()
);

CREATE INDEX ix_request_entries_request ON request_entries (request_id, id);
