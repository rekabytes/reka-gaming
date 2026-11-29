-- Resellers and the free seller. Each has their own sign-in on the seller
-- page and makes keys from what the admin allows.
--
-- price_sen   price per key in sen (RM 20 = 2000). 0 means free: no balance
--             is needed or spent.
-- balance     keys paid for and not made yet. The admin adds to it after a
--             payment; each key a paid seller makes takes one.
-- monthly_cap most keys a seller may make in one calendar month, Malaysia
--             time. NULL means no cap.
CREATE TABLE sellers (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    username TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    password_hash TEXT NOT NULL,
    price_sen INTEGER NOT NULL CHECK (price_sen >= 0),
    balance INTEGER NOT NULL DEFAULT 0 CHECK (balance >= 0),
    monthly_cap INTEGER CHECK (monthly_cap > 0),
    created_at BIGINT NOT NULL,
    disabled_at BIGINT
);

-- Every top-up the admin records, with what was paid.
CREATE TABLE seller_topups (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    seller_id BIGINT NOT NULL REFERENCES sellers(id) ON DELETE CASCADE,
    keys INTEGER NOT NULL CHECK (keys > 0),
    paid_sen INTEGER NOT NULL CHECK (paid_sen >= 0),
    note TEXT NOT NULL,
    created_at BIGINT NOT NULL
);
CREATE INDEX seller_topups_seller ON seller_topups (seller_id, created_at DESC);

-- Seller page sessions, like admin_sessions: the hash of the signed token,
-- so signing out or disabling the seller ends it.
CREATE TABLE seller_sessions (
    token_hash TEXT PRIMARY KEY,
    seller_id BIGINT NOT NULL REFERENCES sellers(id) ON DELETE CASCADE,
    expires_at BIGINT NOT NULL
);
CREATE INDEX seller_sessions_expiry ON seller_sessions (expires_at);

-- Who made a key. NULL for keys the admin made.
ALTER TABLE activation_keys ADD COLUMN seller_id BIGINT REFERENCES sellers(id) ON DELETE SET NULL;
CREATE INDEX activation_keys_seller ON activation_keys (seller_id, created_at);
