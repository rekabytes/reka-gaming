-- Admin console sessions and its audit log, as in Rooxcode. A session row
-- holds the SHA-256 of the signed token so signing out revokes it.
CREATE TABLE admin_sessions (
    token_hash TEXT PRIMARY KEY,
    expires_at BIGINT NOT NULL
);
CREATE INDEX admin_sessions_expiry ON admin_sessions (expires_at);

CREATE TABLE audit (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    created_at BIGINT NOT NULL,
    action TEXT NOT NULL,
    target TEXT NOT NULL
);
