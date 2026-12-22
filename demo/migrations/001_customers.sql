CREATE TABLE customers (
    id     INT IDENTITY PRIMARY KEY,
    -- 80 characters: some, such as emoji, take two units.
    name   NVARCHAR(160) COLLATE Latin1_General_100_CI_AS NOT NULL,
    email  NVARCHAR(254) COLLATE Latin1_General_100_CI_AS NOT NULL,
    active BIT NOT NULL
);

CREATE INDEX ix_customers_name ON customers (name, id);
