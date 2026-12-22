-- What people do, apart from requests, which have their own history.
CREATE TABLE activity (
    id         INT IDENTITY PRIMARY KEY,
    user_id    INT NOT NULL REFERENCES users (id),
    text       NVARCHAR(1000) NOT NULL,
    created_at DATETIME2(0) NOT NULL DEFAULT SYSUTCDATETIME()
);
