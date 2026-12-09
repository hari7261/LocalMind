CREATE TABLE messages_next (
  id INTEGER PRIMARY KEY,
  conversation_id INTEGER NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
  role TEXT NOT NULL CHECK(role IN ('user','assistant')),
  content TEXT NOT NULL CHECK(length(trim(content)) BETWEEN 1 AND 500000),
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
INSERT INTO messages_next SELECT * FROM messages;
CREATE TABLE preserved_sources AS SELECT * FROM message_sources;
DROP TABLE messages;
ALTER TABLE messages_next RENAME TO messages;
CREATE INDEX messages_conversation ON messages(conversation_id,id);
INSERT INTO message_sources SELECT * FROM preserved_sources;
DROP TABLE preserved_sources;
