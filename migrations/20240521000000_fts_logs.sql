-- Create FTS5 virtual table for logs
-- We store source, message and payload for searching.
-- We also store the original UUID id to link back to the main table.
CREATE VIRTUAL TABLE IF NOT EXISTS logs_fts USING fts5(
    id UNINDEXED, 
    source,
    message,
    payload
);

-- Triggers to keep FTS index in sync with the main logs table
CREATE TRIGGER IF NOT EXISTS logs_ai AFTER INSERT ON logs BEGIN
  INSERT INTO logs_fts(id, source, message, payload) VALUES (new.id, new.source, new.message, new.payload);
END;

CREATE TRIGGER IF NOT EXISTS logs_ad AFTER DELETE ON logs BEGIN
  DELETE FROM logs_fts WHERE id = old.id;
END;

CREATE TRIGGER IF NOT EXISTS logs_au AFTER UPDATE ON logs BEGIN
  UPDATE logs_fts SET 
    source = new.source,
    message = new.message,
    payload = new.payload
  WHERE id = old.id;
END;

-- Populate FTS table with existing data
INSERT INTO logs_fts(id, source, message, payload)
SELECT id, source, message, payload FROM logs;
