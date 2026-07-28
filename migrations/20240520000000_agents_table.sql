-- Create agents table
CREATE TABLE IF NOT EXISTS agents (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    enabled BOOLEAN NOT NULL DEFAULT 1,
    interval_secs INTEGER NOT NULL,
    protocol_type TEXT NOT NULL, -- 'http' or 'rss'
    url TEXT NOT NULL,
    method TEXT -- Only for 'http'
);
