-- PostgreSQL. What SQL Server got in twelve steps, all at once.
--
-- Texts are sorted and searched by the rules of ICU, whatever the ones of the database are:
-- upper and lower case are the same, but accents aren't. The application checks the lengths.

-- For what can't be repeated, not even in another case.
CREATE FUNCTION fold(value TEXT) RETURNS TEXT
    LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE
    RETURN lower(value COLLATE "und-x-icu");

CREATE TABLE customers (
    id      INT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name    TEXT COLLATE "und-x-icu" NOT NULL,
    email   TEXT COLLATE "und-x-icu" NOT NULL,
    active  BOOLEAN NOT NULL,
    -- Goes up with every change, to notice when two people edit the same one.
    version INT NOT NULL DEFAULT 1
);

CREATE INDEX ix_customers_name ON customers (name, id);
CREATE INDEX ix_customers_email ON customers (fold(email));

CREATE TABLE users (
    id            INT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name          TEXT COLLATE "und-x-icu" NOT NULL,
    email         TEXT COLLATE "und-x-icu" NOT NULL,
    password_hash TEXT NOT NULL,
    role          TEXT NOT NULL CHECK (role IN ('viewer', 'editor', 'admin')),
    active        BOOLEAN NOT NULL DEFAULT TRUE,
    -- What they want emails about: changes in their requests, new ones and deadlines.
    emails        BOOLEAN NOT NULL DEFAULT TRUE,
    emails_new    BOOLEAN NOT NULL DEFAULT TRUE,
    emails_due    BOOLEAN NOT NULL DEFAULT TRUE,
    version       INT NOT NULL DEFAULT 1
);

CREATE UNIQUE INDEX uq_users_email ON users (fold(email));

-- Only a digest of each session is stored: it can't be used to sign in.
CREATE TABLE sessions (
    digest     BYTEA PRIMARY KEY,
    user_id    INT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    expires_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX ix_sessions_user ON sessions (user_id);

-- Links to choose a password: one per user, and only their digest is stored.
CREATE TABLE password_links (
    user_id    INT PRIMARY KEY REFERENCES users (id) ON DELETE CASCADE,
    digest     BYTEA NOT NULL UNIQUE,
    expires_at TIMESTAMPTZ NOT NULL
);

-- They are deactivated instead of deleted, so that old requests keep theirs.
CREATE TABLE categories (
    id     INT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name   TEXT COLLATE "und-x-icu" NOT NULL,
    active BOOLEAN NOT NULL DEFAULT TRUE
);

CREATE UNIQUE INDEX uq_categories_name ON categories (fold(name));

CREATE TABLE requests (
    id           INT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    title        TEXT COLLATE "und-x-icu" NOT NULL,
    description  TEXT COLLATE "und-x-icu" NOT NULL,
    status       TEXT NOT NULL DEFAULT 'open'
                 CHECK (status IN ('open', 'in_progress', 'done', 'rejected')),
    created_by   INT NOT NULL REFERENCES users (id),
    assigned_to  INT REFERENCES users (id),
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    version      INT NOT NULL DEFAULT 1,
    -- From 1 (low) to 4 (urgent), so that it can be sorted.
    priority     INT NOT NULL DEFAULT 2 CHECK (priority BETWEEN 1 AND 4),
    category_id  INT REFERENCES categories (id),
    due          DATE,
    -- Date of the last reminder's deadline: if the deadline changes, there is another.
    reminded_for DATE
);

CREATE INDEX ix_requests_created_by ON requests (created_by, id);
CREATE INDEX ix_requests_status ON requests (status, id);

-- Comments and changes of each request, which are never edited.
CREATE TABLE request_entries (
    id         INT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    request_id INT NOT NULL REFERENCES requests (id),
    user_id    INT NOT NULL REFERENCES users (id),
    comment    BOOLEAN NOT NULL,
    text       TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX ix_request_entries_request ON request_entries (request_id, id);

-- Files of each request. They live here so that backups include them.
CREATE TABLE attachments (
    id         INT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    request_id INT NOT NULL REFERENCES requests (id),
    user_id    INT NOT NULL REFERENCES users (id),
    name       TEXT NOT NULL,
    size       INT NOT NULL,
    content    BYTEA NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX ix_attachments_request ON attachments (request_id, id);

-- What people do, apart from requests, which have their own history.
CREATE TABLE activity (
    id         INT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    user_id    INT NOT NULL REFERENCES users (id),
    text       TEXT COLLATE "und-x-icu" NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
