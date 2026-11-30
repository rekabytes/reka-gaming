-- A seller signs in first with the password the admin sent them in chat,
-- then must choose their own before making keys. The admin setting a new
-- password (a reset) turns this on again. Existing sellers keep theirs.
ALTER TABLE sellers ADD COLUMN must_change_password BOOLEAN NOT NULL DEFAULT false;
