-- Reka Bytes accounts. A user is keyed by the issuer and the OIDC subject,
-- never by email: an email can change, the subject cannot.
CREATE TABLE users (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    issuer TEXT NOT NULL,
    subject TEXT NOT NULL,
    name TEXT,
    email TEXT,
    email_verified BOOLEAN NOT NULL DEFAULT FALSE,
    picture TEXT,
    first_sign_in BIGINT NOT NULL,
    last_sign_in BIGINT NOT NULL,
    UNIQUE (issuer, subject)
);

-- One row per signed-in copy of the desktop app. Only SHA-256 hashes of the
-- tokens are stored.
CREATE TABLE device_sessions (
    id TEXT PRIMARY KEY,
    user_id BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    device_name TEXT NOT NULL,
    access_hash TEXT NOT NULL UNIQUE,
    refresh_hash TEXT NOT NULL UNIQUE,
    access_expires_at BIGINT NOT NULL,
    expires_at BIGINT NOT NULL,
    created_at BIGINT NOT NULL,
    last_active BIGINT NOT NULL
);
CREATE INDEX device_sessions_user ON device_sessions (user_id, last_active DESC);
CREATE INDEX device_sessions_expiry ON device_sessions (expires_at);

-- Refresh tokens already rotated away. A replay inside the grace window
-- rotates again; a later replay revokes the device.
CREATE TABLE used_refresh_tokens (
    token_hash TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES device_sessions(id) ON DELETE CASCADE,
    used_at BIGINT NOT NULL
);
