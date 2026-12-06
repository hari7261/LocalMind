CREATE TABLE workflow_schedules(
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 workflow_id INTEGER NOT NULL REFERENCES workflows(id) ON DELETE CASCADE,
 model_id INTEGER NOT NULL REFERENCES models(id) ON DELETE CASCADE,
 input TEXT NOT NULL, next_at INTEGER NOT NULL,
 interval_seconds INTEGER CHECK(interval_seconds IS NULL OR interval_seconds BETWEEN 900 AND 604800),
 enabled INTEGER NOT NULL DEFAULT 1 CHECK(enabled IN(0,1)),
 last_run INTEGER REFERENCES workflow_runs(id) ON DELETE SET NULL
);
CREATE INDEX workflow_schedules_due ON workflow_schedules(enabled,next_at);
