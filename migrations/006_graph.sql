CREATE TABLE workflow_graphs(
 workflow_id INTEGER PRIMARY KEY REFERENCES workflows(id) ON DELETE CASCADE,
 definition TEXT NOT NULL CHECK(length(definition)<=100000)
);
CREATE TABLE workflow_graph_trace(
 run_id INTEGER NOT NULL REFERENCES workflow_runs(id) ON DELETE CASCADE,
 ordinal INTEGER NOT NULL, node_id TEXT NOT NULL, output TEXT NOT NULL,
 PRIMARY KEY(run_id,ordinal)
);
