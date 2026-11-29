-- Keys an admin creates with `reka-api keys create` and gives to a user. A
-- key is tied to one account when it is redeemed. Only its SHA-256 hash is
-- stored; the key itself is printed once.
CREATE TABLE activation_keys (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    key_hash TEXT NOT NULL UNIQUE,
    label TEXT NOT NULL,
    -- How many signed-in PCs the account may have at once.
    max_devices INTEGER NOT NULL DEFAULT 3,
    -- Days the activation lasts after redemption. NULL never expires.
    valid_days INTEGER,
    created_at BIGINT NOT NULL,
    redeemed_by BIGINT REFERENCES users(id) ON DELETE SET NULL,
    redeemed_at BIGINT,
    expires_at BIGINT,
    revoked_at BIGINT
);
CREATE INDEX activation_keys_user ON activation_keys (redeemed_by);

-- Failed redemptions, for the 5-per-10-minutes limit.
CREATE TABLE activation_attempts (
    user_id BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    attempted_at BIGINT NOT NULL
);
CREATE INDEX activation_attempts_user ON activation_attempts (user_id, attempted_at);
