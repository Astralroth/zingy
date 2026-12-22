-- Goes up with every change, to notice when two people edit the same customer.
ALTER TABLE customers ADD version INT NOT NULL CONSTRAINT df_customers_version DEFAULT 1;
