-- Some services count their limits for each model, so the counters need to know it. Empty means: all models together.
ALTER TABLE quota RENAME TO quota_before;
CREATE TABLE quota (
  provider_id INTEGER NOT NULL, day INTEGER NOT NULL, model TEXT NOT NULL DEFAULT '',
  requests INTEGER NOT NULL DEFAULT 0, tokens INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (provider_id, day, model)
) WITHOUT ROWID;
INSERT INTO quota(provider_id, day, requests, tokens) SELECT provider_id, day, requests, tokens FROM quota_before;
DROP TABLE quota_before;
-- Such a provider only ever gets recordings, never chat text or pictures.
ALTER TABLE providers ADD COLUMN hearing_only INTEGER NOT NULL DEFAULT 0;
-- Whether the group knows that he can see and hear. Groups from before that are told once, before he uses it unasked.
ALTER TABLE groups ADD COLUMN told INTEGER NOT NULL DEFAULT 0;
