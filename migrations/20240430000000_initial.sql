-- Initial migration
CREATE TABLE IF NOT EXISTS user (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    login TEXT NOT NULL UNIQUE,
    password_hash TEXT NOT NULL,
    role TEXT NOT NULL DEFAULT 'User'
);

CREATE TABLE IF NOT EXISTS logs (
    id BLOB PRIMARY KEY NOT NULL,
    timestamp DATETIME NOT NULL,
    source TEXT NOT NULL,
    level TEXT NOT NULL,
    message TEXT NOT NULL,
    payload TEXT
);

CREATE TABLE IF NOT EXISTS user_sessions (
    id TEXT PRIMARY KEY NOT NULL,
    user_id INTEGER NOT NULL,
    user_agent TEXT,
    ip_address TEXT,
    expires_at DATETIME NOT NULL,
    FOREIGN KEY(user_id) REFERENCES user(id)
);

-- Create initial admin user (password: admin123)
-- Hash generated via argon2: $argon2id$v=19$m=19456,t=2,p=1$u0Lw7GvYvE1M+6nK5GjUog$M9X+yL6YhZq5xU7v/N6mQw
-- Wait, I should probably not hardcode a specific hash here if it might differ.
-- But for a start, let's just create the tables.
