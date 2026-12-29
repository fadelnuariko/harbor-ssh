-- Phase 2 design only; apply once. Enable FKs on each sqlx connection.
PRAGMA foreign_keys=ON;
CREATE TABLE users (
 id TEXT PRIMARY KEY, login TEXT NOT NULL UNIQUE, auth_phc TEXT NOT NULL,
 box_pub BLOB NOT NULL CHECK(length(box_pub)=32), sign_pub BLOB NOT NULL CHECK(length(sign_pub)=32),
 token_generation INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE TABLE teams (
 id TEXT PRIMARY KEY, epoch INTEGER NOT NULL CHECK(epoch>0),
 seq INTEGER NOT NULL DEFAULT 0, roster BLOB NOT NULL, roster_signature BLOB NOT NULL,
 signed_by TEXT NOT NULL REFERENCES users(id)
) STRICT;
CREATE TABLE memberships (
 team_id TEXT NOT NULL REFERENCES teams(id), user_id TEXT NOT NULL REFERENCES users(id),
 role TEXT NOT NULL CHECK(role IN ('admin','reader')), PRIMARY KEY(team_id,user_id)
) STRICT;
CREATE TABLE envelopes (
 team_id TEXT NOT NULL, user_id TEXT NOT NULL, epoch INTEGER NOT NULL,
 sealed_key BLOB NOT NULL, signature BLOB NOT NULL, signer TEXT NOT NULL REFERENCES users(id),
 PRIMARY KEY(team_id,user_id,epoch),
 FOREIGN KEY(team_id,user_id) REFERENCES memberships(team_id,user_id) ON DELETE CASCADE
) STRICT;
CREATE TABLE team_items (
 team_id TEXT NOT NULL REFERENCES teams(id), item_id TEXT NOT NULL,
 version INTEGER NOT NULL CHECK(version>0), epoch INTEGER NOT NULL CHECK(epoch>0),
 seq INTEGER NOT NULL CHECK(seq>0), deleted INTEGER NOT NULL CHECK(deleted IN (0,1)),
 nonce BLOB NOT NULL CHECK(length(nonce)=12), ciphertext BLOB NOT NULL CHECK(length(ciphertext)>=16),
 signer TEXT NOT NULL, signature BLOB NOT NULL CHECK(length(signature)=64),
 PRIMARY KEY(team_id,item_id), UNIQUE(team_id,seq), UNIQUE(team_id,epoch,nonce)
) STRICT;
