-- One PC per key, sharing alerts and bans.
--
-- A PC is identified by a salted SHA-256 of the operating system's machine
-- ID (IOPlatformUUID on macOS, MachineGuid on Windows), sent by the app.

-- The PC each device session was opened on. NULL for sessions from apps
-- older than this change.
ALTER TABLE device_sessions ADD COLUMN machine_id TEXT;

-- The PCs a key is bound to, up to its max_devices. The first PC that
-- redeems the key is bound; the admin can reset the list.
CREATE TABLE key_machines (
    key_id BIGINT NOT NULL REFERENCES activation_keys(id) ON DELETE CASCADE,
    machine_id TEXT NOT NULL,
    device_name TEXT NOT NULL,
    first_seen BIGINT NOT NULL,
    last_seen BIGINT NOT NULL,
    PRIMARY KEY (key_id, machine_id)
);

-- New keys allow one PC unless the admin picks more.
ALTER TABLE activation_keys ALTER COLUMN max_devices SET DEFAULT 1;

-- A banned account cannot sign in, and every request from it is refused.
ALTER TABLE users ADD COLUMN banned_at BIGINT;
ALTER TABLE users ADD COLUMN ban_reason TEXT;

-- What the admin sees as possible sharing:
--   second_pc       an activated account was used on a PC past the key's limit
--   copied_session  a session's tokens were used from a different PC
CREATE TABLE device_alerts (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    user_id BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    key_id BIGINT REFERENCES activation_keys(id) ON DELETE SET NULL,
    kind TEXT NOT NULL,
    machine_id TEXT NOT NULL,
    device_name TEXT NOT NULL,
    created_at BIGINT NOT NULL
);
CREATE INDEX device_alerts_recent ON device_alerts (created_at DESC);
CREATE INDEX device_alerts_user ON device_alerts (user_id, machine_id, kind, created_at);
