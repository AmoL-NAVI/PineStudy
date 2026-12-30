ALTER TABLE decks ADD COLUMN new_limit INTEGER CHECK(new_limit BETWEEN 0 AND 9999);
ALTER TABLE decks ADD COLUMN archived INTEGER NOT NULL DEFAULT 0;
CREATE UNIQUE INDEX sibling_name ON decks(ifnull(parent_id,0),name COLLATE NOCASE);
CREATE TABLE packages(
 digest TEXT PRIMARY KEY, filename TEXT NOT NULL, format TEXT NOT NULL,
 imported_ms INTEGER NOT NULL, report TEXT NOT NULL CHECK(json_valid(report))
) STRICT;
CREATE TABLE assets(digest TEXT PRIMARY KEY, mime TEXT NOT NULL, data BLOB NOT NULL, preview BLOB) STRICT;
CREATE TABLE package_media(
 package TEXT NOT NULL REFERENCES packages, name TEXT NOT NULL, digest TEXT NOT NULL REFERENCES assets,
 PRIMARY KEY(package,name)
) STRICT;
CREATE TABLE models(digest TEXT PRIMARY KEY, config TEXT NOT NULL CHECK(json_valid(config))) STRICT;
ALTER TABLE notes ADD COLUMN package TEXT REFERENCES packages;
ALTER TABLE notes ADD COLUMN model TEXT REFERENCES models;
ALTER TABLE notes ADD COLUMN fingerprint TEXT;
ALTER TABLE cards ADD COLUMN suspended INTEGER NOT NULL DEFAULT 0;
ALTER TABLE cards ADD COLUMN deleted INTEGER NOT NULL DEFAULT 0;
ALTER TABLE cards ADD COLUMN marked INTEGER NOT NULL DEFAULT 0;
ALTER TABLE cards ADD COLUMN issue TEXT NOT NULL DEFAULT '';
ALTER TABLE cards ADD COLUMN face TEXT CHECK(json_valid(face));
ALTER TABLE cards ADD COLUMN edited INTEGER NOT NULL DEFAULT 0;
ALTER TABLE review_log ADD COLUMN day TEXT;
ALTER TABLE review_log ADD COLUMN prior_due INTEGER;
ALTER TABLE review_log ADD COLUMN prior_retention REAL;
ALTER TABLE review_log ADD COLUMN deck INTEGER REFERENCES decks;
UPDATE review_log SET day=date(reviewed_ms/1000,'unixepoch','localtime'),deck=(SELECT deck_id FROM cards WHERE id=card_id);
CREATE INDEX reviews_day ON review_log(day,card_id);
CREATE TABLE review_undo(log_id INTEGER PRIMARY KEY REFERENCES review_log, at_ms INTEGER NOT NULL) STRICT;
CREATE VIEW effective_reviews AS SELECT * FROM review_log WHERE id NOT IN (SELECT log_id FROM review_undo);
CREATE TABLE daily(id INTEGER PRIMARY KEY CHECK(id=1), new_limit INTEGER NOT NULL CHECK(new_limit BETWEEN 0 AND 9999)) STRICT;
INSERT INTO daily VALUES(1,20);
PRAGMA user_version=2;
