CREATE TABLE chunk_embeddings (
 chunk_id INTEGER NOT NULL REFERENCES chunks(id) ON DELETE CASCADE,
 model_hash TEXT NOT NULL, vector BLOB NOT NULL,
 PRIMARY KEY(chunk_id,model_hash)
);
CREATE INDEX chunk_embeddings_model ON chunk_embeddings(model_hash);
