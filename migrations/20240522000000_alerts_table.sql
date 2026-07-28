-- Create alerts table
CREATE TABLE IF NOT EXISTS alerts (
    id BLOB PRIMARY KEY NOT NULL,
    timestamp DATETIME NOT NULL,
    severity TEXT NOT NULL, -- 'Info', 'Warning', 'Critical'
    message TEXT NOT NULL,
    source TEXT NOT NULL,
    acknowledged BOOLEAN NOT NULL DEFAULT 0
);

-- Index for unacknowledged alerts
CREATE INDEX IF NOT EXISTS idx_alerts_unacknowledged ON alerts(acknowledged) WHERE acknowledged = 0;
