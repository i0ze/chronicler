-- Pre-aggregate log stats to avoid expensive GROUP BY on large 'logs' table
CREATE TABLE log_stats (
    bucket TEXT PRIMARY KEY,
    count INTEGER NOT NULL DEFAULT 0
);

-- Initialize with existing data
INSERT INTO log_stats (bucket, count)
SELECT strftime('%Y-%m-%dT%H:00:00Z', timestamp), count(*)
FROM logs
GROUP BY 1
ON CONFLICT(bucket) DO UPDATE SET count = excluded.count;

-- Trigger to keep stats in sync
CREATE TRIGGER increment_log_stats
AFTER INSERT ON logs
BEGIN
    INSERT INTO log_stats (bucket, count)
    VALUES (strftime('%Y-%m-%dT%H:00:00Z', NEW.timestamp), 1)
    ON CONFLICT(bucket) DO UPDATE SET count = count + 1;
END;

-- Handle deletions if they ever happen
CREATE TRIGGER decrement_log_stats
AFTER DELETE ON logs
BEGIN
    UPDATE log_stats 
    SET count = count - 1 
    WHERE bucket = strftime('%Y-%m-%dT%H:00:00Z', OLD.timestamp);
END;
