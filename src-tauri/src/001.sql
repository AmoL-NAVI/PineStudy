CREATE TABLE sessions(
 id INTEGER PRIMARY KEY, subject TEXT NOT NULL CHECK(length(subject) BETWEEN 1 AND 24),
 mode TEXT NOT NULL CHECK(mode IN ('free','pomodoro','break')),
 started_ms INTEGER NOT NULL, ended_ms INTEGER, utc_offset INTEGER NOT NULL,
 elapsed_ms INTEGER NOT NULL CHECK(elapsed_ms>=0), count_sleep INTEGER NOT NULL CHECK(count_sleep IN (0,1))
) STRICT;
CREATE UNIQUE INDEX one_open ON sessions((1)) WHERE ended_ms IS NULL;
CREATE INDEX sessions_ended ON sessions(ended_ms,subject);
CREATE TABLE session_days(
 session_id INTEGER NOT NULL REFERENCES sessions(id), day TEXT NOT NULL CHECK(length(day)=10),
 elapsed_ms INTEGER NOT NULL CHECK(elapsed_ms>0), PRIMARY KEY(session_id,day)
) STRICT;
CREATE INDEX days_by_date ON session_days(day,session_id);
CREATE TABLE workspace(
 id INTEGER PRIMARY KEY CHECK(id=1), active_id INTEGER REFERENCES sessions(id),
 state TEXT NOT NULL CHECK(json_valid(state)), checkpoint_ms INTEGER NOT NULL
) STRICT;
CREATE TABLE layout(id INTEGER PRIMARY KEY CHECK(id=1), x INTEGER NOT NULL, y INTEGER NOT NULL) STRICT;
CREATE TABLE decks(id INTEGER PRIMARY KEY, parent_id INTEGER REFERENCES decks(id), name TEXT NOT NULL) STRICT;
CREATE TABLE notes(
 id INTEGER PRIMARY KEY, source TEXT NOT NULL, guid TEXT NOT NULL, markdown TEXT NOT NULL,
 fields TEXT NOT NULL CHECK(json_valid(fields)), tags TEXT NOT NULL DEFAULT '[]' CHECK(json_valid(tags)),
 UNIQUE(source,guid)
) STRICT;
CREATE TABLE cards(
 id INTEGER PRIMARY KEY, deck_id INTEGER NOT NULL REFERENCES decks(id), note_id INTEGER NOT NULL REFERENCES notes(id),
 template_ordinal INTEGER NOT NULL CHECK(template_ordinal>=0), UNIQUE(note_id, template_ordinal)
) STRICT;
CREATE INDEX by_deck ON cards(deck_id);
CREATE TABLE scheduling_state(
 card_id INTEGER PRIMARY KEY REFERENCES cards(id), revision INTEGER NOT NULL DEFAULT 0 CHECK(revision>=0),
 due_ms INTEGER NOT NULL, memory TEXT CHECK(json_valid(memory)), retention REAL NOT NULL CHECK(retention BETWEEN 0.75 AND 0.97),
 algorithm TEXT NOT NULL
) STRICT;
CREATE INDEX cards_due ON scheduling_state(due_ms);
CREATE TABLE review_log(
 id INTEGER PRIMARY KEY, card_id INTEGER NOT NULL REFERENCES cards(id), prior_revision INTEGER NOT NULL,
 rating INTEGER NOT NULL CHECK(rating BETWEEN 1 AND 4), reviewed_ms INTEGER NOT NULL, next_due_ms INTEGER NOT NULL,
 raw TEXT NOT NULL CHECK(json_valid(raw)), before_state TEXT, after_state TEXT NOT NULL CHECK(json_valid(after_state)),
 retention REAL NOT NULL, algorithm TEXT NOT NULL, UNIQUE(card_id,prior_revision)
) STRICT;
CREATE INDEX reviews_by_time ON review_log(reviewed_ms);
INSERT INTO decks VALUES(1,NULL,'英语 · 示例');
INSERT INTO notes(id,source,guid,markdown,fields) VALUES(1,'sample','pine-m0-001','serene','{"front":"serene","back":"宁静的，安详的","example":"The lake was serene at dawn."}');
INSERT INTO cards VALUES(1,1,1,0);
INSERT INTO scheduling_state VALUES(1,0,0,NULL,0.9,'ts-fsrs@5.4.2 / FSRS-6.0');
PRAGMA user_version=1;
