ALTER TABLE users ADD COLUMN real_name TEXT NOT NULL DEFAULT ''
    CHECK(length(real_name) <= 100);
