-- Managed by administrators. They are deactivated instead of deleted, so that
-- old requests keep theirs.
CREATE TABLE categories (
    id     INT IDENTITY PRIMARY KEY,
    -- 50 characters: some, such as emoji, take two units.
    name   NVARCHAR(100) COLLATE Latin1_General_100_CI_AS NOT NULL UNIQUE,
    active BIT NOT NULL DEFAULT 1
);

ALTER TABLE requests ADD
    -- From 1 (low) to 4 (urgent), so that it can be sorted.
    priority    INT NOT NULL CONSTRAINT df_requests_priority DEFAULT 2
                CONSTRAINT ck_requests_priority CHECK (priority BETWEEN 1 AND 4),
    category_id INT CONSTRAINT fk_requests_category REFERENCES categories (id),
    due         DATE;
