-- Phase 2 only. Separate file per server/account. Private identity keys belong in the encrypted personal vault.
PRAGMA foreign_keys=ON;
CREATE TABLE teams (
 id TEXT PRIMARY KEY, epoch INTEGER NOT NULL, cursor INTEGER NOT NULL DEFAULT 0,
 signed_roster BLOB NOT NULL, envelope BLOB NOT NULL
) STRICT;
CREATE TABLE team_items (
 team_id TEXT NOT NULL REFERENCES teams(id), item_id TEXT NOT NULL,
 version INTEGER NOT NULL CHECK(version>0), epoch INTEGER NOT NULL CHECK(epoch>0),
 seq INTEGER NOT NULL CHECK(seq>0), deleted INTEGER NOT NULL CHECK(deleted IN (0,1)),
 nonce BLOB NOT NULL CHECK(length(nonce)=12), ciphertext BLOB NOT NULL CHECK(length(ciphertext)>=16),
 signer TEXT NOT NULL, signature BLOB NOT NULL CHECK(length(signature)=64),
 PRIMARY KEY(team_id,item_id), UNIQUE(team_id,seq), UNIQUE(team_id,epoch,nonce)
) STRICT;
CREATE TABLE outbox (
 team_id TEXT NOT NULL REFERENCES teams(id), item_id TEXT NOT NULL,
 base_version INTEGER NOT NULL, epoch INTEGER NOT NULL, signed_ciphertext BLOB NOT NULL,
 PRIMARY KEY(team_id,item_id)
) STRICT;
