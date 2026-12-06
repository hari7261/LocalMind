CREATE TABLE models (
 id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, path TEXT NOT NULL UNIQUE,
 bytes INTEGER NOT NULL CHECK(bytes>0), sha256 TEXT NOT NULL
);
CREATE TABLE documents (
 id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, content_hash TEXT NOT NULL UNIQUE
);
CREATE TABLE chunks (
 id INTEGER PRIMARY KEY AUTOINCREMENT, document_id INTEGER NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
 ordinal INTEGER NOT NULL, body TEXT NOT NULL, UNIQUE(document_id,ordinal)
);
CREATE VIRTUAL TABLE chunks_fts USING fts5(body,content='chunks',content_rowid='id');
CREATE TRIGGER chunks_ai AFTER INSERT ON chunks BEGIN INSERT INTO chunks_fts(rowid,body) VALUES(new.id,new.body); END;
CREATE TRIGGER chunks_ad AFTER DELETE ON chunks BEGIN INSERT INTO chunks_fts(chunks_fts,rowid,body) VALUES('delete',old.id,old.body); END;
CREATE TABLE workflows (
 id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, instructions TEXT NOT NULL
);
CREATE TABLE workflow_runs (
 id INTEGER PRIMARY KEY AUTOINCREMENT, workflow_id INTEGER NOT NULL REFERENCES workflows(id) ON DELETE CASCADE,
 status TEXT NOT NULL CHECK(status IN ('running','completed','failed','cancelled','interrupted')),
 output TEXT NOT NULL DEFAULT '', created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE TABLE message_sources (
 message_id INTEGER NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
 ordinal INTEGER NOT NULL, document_name TEXT NOT NULL, chunk_ordinal INTEGER NOT NULL, excerpt TEXT NOT NULL,
 PRIMARY KEY(message_id,ordinal)
);
UPDATE workflow_runs SET status='interrupted' WHERE status='running';
