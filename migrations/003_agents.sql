CREATE TABLE agents (
 id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, instructions TEXT NOT NULL,
 allow_search INTEGER NOT NULL CHECK(allow_search IN (0,1)), allow_calc INTEGER NOT NULL CHECK(allow_calc IN (0,1))
);
CREATE TABLE agent_runs (
 id INTEGER PRIMARY KEY AUTOINCREMENT, agent_id INTEGER NOT NULL REFERENCES agents(id) ON DELETE CASCADE,
 status TEXT NOT NULL CHECK(status IN ('running','completed','failed','cancelled','interrupted')), input TEXT NOT NULL, output TEXT NOT NULL DEFAULT ''
);
CREATE TABLE agent_steps (
 run_id INTEGER NOT NULL REFERENCES agent_runs(id) ON DELETE CASCADE, ordinal INTEGER NOT NULL,
 action TEXT NOT NULL, observation TEXT NOT NULL, PRIMARY KEY(run_id,ordinal)
);
CREATE TABLE workflow_steps (
 workflow_id INTEGER NOT NULL REFERENCES workflows(id) ON DELETE CASCADE, ordinal INTEGER NOT NULL, instructions TEXT NOT NULL,
 PRIMARY KEY(workflow_id,ordinal)
);
INSERT INTO workflow_steps SELECT id,1,instructions FROM workflows;
INSERT INTO workflow_steps SELECT id,2,'Review the draft against evidence and correct unsupported claims.' FROM workflows;
CREATE TABLE workflow_run_steps (
 run_id INTEGER NOT NULL REFERENCES workflow_runs(id) ON DELETE CASCADE, ordinal INTEGER NOT NULL, output TEXT NOT NULL,
 PRIMARY KEY(run_id,ordinal)
);
