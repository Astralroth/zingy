-- Whether they want emails about requests.
ALTER TABLE users ADD emails BIT NOT NULL CONSTRAINT df_users_emails DEFAULT 1;

-- Date of the last reminder's deadline: if the deadline changes, there is another.
ALTER TABLE requests ADD reminded_for DATE;
