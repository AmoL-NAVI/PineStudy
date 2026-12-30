-- NULL means first reminder, derived from the local study day.
ALTER TABLE study_entries ADD COLUMN review_due INTEGER;
ALTER TABLE study_entries ADD COLUMN review_memory TEXT;
ALTER TABLE study_entries ADD COLUMN revision INTEGER NOT NULL DEFAULT 0;
ALTER TABLE study_entries ADD COLUMN last_rating INTEGER CHECK(last_rating BETWEEN 1 AND 4);
CREATE INDEX study_due ON study_entries(review_due, day);
PRAGMA user_version=5;
