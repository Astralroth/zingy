-- Goes up with every change, to notice when two administrators edit the same user.
ALTER TABLE users ADD version INT NOT NULL CONSTRAINT df_users_version DEFAULT 1;
