-- Row ids, original fields, package maps and the FSRS ledger stay in place.
CREATE INDEX note_guid ON notes(guid);
CREATE TABLE native_cards(
 card_id INTEGER PRIMARY KEY REFERENCES cards,
 uid TEXT NOT NULL UNIQUE,
 body TEXT NOT NULL CHECK(json_valid(body) AND json_extract(body,'$.version') IS 1
   AND json_extract(body,'$.id') IS uid)
) STRICT;
PRAGMA user_version=3;
