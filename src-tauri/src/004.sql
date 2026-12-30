CREATE TABLE study_plans(
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 name TEXT NOT NULL, subject TEXT NOT NULL,
 target REAL NOT NULL CHECK(target BETWEEN 0 AND 1000000000),
 progress REAL NOT NULL CHECK(progress BETWEEN 0 AND 1000000000),
 unit TEXT NOT NULL, finish TEXT, position INTEGER NOT NULL
) STRICT;
CREATE TABLE study_entries(
 id TEXT PRIMARY KEY NOT NULL DEFAULT (lower(hex(randomblob(16)))),
 day TEXT NOT NULL, subject TEXT NOT NULL, topic TEXT NOT NULL, note TEXT NOT NULL,
 created_ms INTEGER NOT NULL, updated_ms INTEGER NOT NULL CHECK(updated_ms>=created_ms)
) STRICT;
CREATE INDEX study_by_day ON study_entries(day,created_ms,id);
PRAGMA user_version=4;
