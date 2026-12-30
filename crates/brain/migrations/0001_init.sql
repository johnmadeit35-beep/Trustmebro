-- One schema for every database file (app, production, demo, simulation). Times are unix seconds.
-- `paused` is 0 for no, 1 for yes, or the time at which the pause ends.
CREATE TABLE kv (key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;

CREATE TABLE sessions (
  id INTEGER PRIMARY KEY, token_hash BLOB NOT NULL UNIQUE, csrf TEXT NOT NULL,
  created_at INTEGER NOT NULL, seen_at INTEGER NOT NULL, expires_at INTEGER NOT NULL,
  agent TEXT NOT NULL DEFAULT '', ip TEXT NOT NULL DEFAULT ''
);

CREATE TABLE providers (
  id INTEGER PRIMARY KEY, kind TEXT NOT NULL, label TEXT NOT NULL, base_url TEXT NOT NULL,
  key_enc BLOB, key_hint TEXT NOT NULL DEFAULT '',
  enabled INTEGER NOT NULL DEFAULT 1, priority INTEGER NOT NULL DEFAULT 0,
  free_models TEXT NOT NULL DEFAULT '[]', models TEXT NOT NULL DEFAULT '[]',
  rpm INTEGER NOT NULL DEFAULT 10, rpd INTEGER NOT NULL DEFAULT 0, daily_tokens INTEGER NOT NULL DEFAULT 0,
  timeout_s INTEGER NOT NULL DEFAULT 30, last_ok INTEGER, last_error TEXT, created_at INTEGER NOT NULL
);
CREATE TABLE quota (
  provider_id INTEGER NOT NULL, day INTEGER NOT NULL, requests INTEGER NOT NULL DEFAULT 0, tokens INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (provider_id, day)
) WITHOUT ROWID;

CREATE TABLE groups (
  id INTEGER PRIMARY KEY, title TEXT NOT NULL, username TEXT, kind TEXT NOT NULL DEFAULT 'supergroup',
  photo TEXT, status TEXT NOT NULL DEFAULT 'active', permissions TEXT NOT NULL DEFAULT '{}',
  settings TEXT NOT NULL DEFAULT '{}', mood TEXT, mood_until INTEGER, paused INTEGER NOT NULL DEFAULT 0,
  joins INTEGER NOT NULL DEFAULT 0, joined_at INTEGER NOT NULL, observe_until INTEGER NOT NULL DEFAULT 0,
  last_activity INTEGER, serious_until INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE members (
  group_id INTEGER NOT NULL REFERENCES groups(id) ON DELETE CASCADE ON UPDATE CASCADE, user_id INTEGER NOT NULL,
  name TEXT NOT NULL, username TEXT, avatar TEXT,
  consent TEXT NOT NULL DEFAULT 'unknown', roast INTEGER NOT NULL DEFAULT 1, stickers INTEGER NOT NULL DEFAULT 1,
  contact TEXT NOT NULL DEFAULT 'normal', last_seen INTEGER,
  PRIMARY KEY (group_id, user_id)
) WITHOUT ROWID;

-- Working memory. Trimmed to the context window and the retention period.
CREATE TABLE messages (
  id INTEGER PRIMARY KEY, group_id INTEGER NOT NULL REFERENCES groups(id) ON DELETE CASCADE ON UPDATE CASCADE,
  tg_id INTEGER NOT NULL, user_id INTEGER NOT NULL, name TEXT NOT NULL, text TEXT NOT NULL,
  kind TEXT NOT NULL DEFAULT 'text', reply_to INTEGER, thread INTEGER NOT NULL DEFAULT 0,
  topic TEXT NOT NULL DEFAULT '', at INTEGER NOT NULL, bot INTEGER NOT NULL DEFAULT 0,
  UNIQUE (group_id, tg_id)
);
CREATE INDEX messages_at ON messages(group_id, at);

CREATE TABLE memories (
  id INTEGER PRIMARY KEY, group_id INTEGER NOT NULL REFERENCES groups(id) ON DELETE CASCADE ON UPDATE CASCADE, member_id INTEGER,
  kind TEXT NOT NULL, key TEXT NOT NULL DEFAULT '', value TEXT NOT NULL,
  consent TEXT NOT NULL, confidence REAL NOT NULL DEFAULT 1,
  created_at INTEGER NOT NULL, confirmed_at INTEGER NOT NULL, expires_at INTEGER,
  embedding BLOB, embed_model TEXT
);
CREATE INDEX memories_group ON memories(group_id, member_id);
CREATE VIRTUAL TABLE memories_fts USING fts5(value, content='memories', content_rowid='id', tokenize='porter unicode61');
CREATE TRIGGER memories_ai AFTER INSERT ON memories BEGIN INSERT INTO memories_fts(rowid, value) VALUES (new.id, new.value); END;
CREATE TRIGGER memories_ad AFTER DELETE ON memories BEGIN INSERT INTO memories_fts(memories_fts, rowid, value) VALUES ('delete', old.id, old.value); END;
CREATE TRIGGER memories_au AFTER UPDATE OF value ON memories BEGIN
  INSERT INTO memories_fts(memories_fts, rowid, value) VALUES ('delete', old.id, old.value);
  INSERT INTO memories_fts(rowid, value) VALUES (new.id, new.value);
END;
-- Phrase counters used to suggest inside jokes. `users` is a JSON array of ids, capped small.
CREATE TABLE phrases (
  group_id INTEGER NOT NULL REFERENCES groups(id) ON DELETE CASCADE ON UPDATE CASCADE, phrase TEXT NOT NULL,
  n INTEGER NOT NULL, users TEXT NOT NULL, last_at INTEGER NOT NULL, PRIMARY KEY (group_id, phrase)
) WITHOUT ROWID;

-- Everything the bot sent. This is its self memory and the per-group sending history.
CREATE TABLE sent (
  id INTEGER PRIMARY KEY, group_id INTEGER NOT NULL REFERENCES groups(id) ON DELETE CASCADE ON UPDATE CASCADE, tg_id INTEGER, at INTEGER NOT NULL,
  kind TEXT NOT NULL, origin TEXT NOT NULL, text TEXT NOT NULL DEFAULT '', content_id INTEGER, sticker_id INTEGER,
  target_user INTEGER, topic TEXT NOT NULL DEFAULT '', category TEXT NOT NULL DEFAULT '',
  score REAL NOT NULL DEFAULT 0, memory_ids TEXT NOT NULL DEFAULT '[]'
);
CREATE INDEX sent_group ON sent(group_id, at);
CREATE TABLE decisions (
  id INTEGER PRIMARY KEY, group_id INTEGER NOT NULL, at INTEGER NOT NULL, trigger TEXT NOT NULL, action TEXT NOT NULL,
  summary TEXT NOT NULL, confidence REAL, relevance REAL, humor REAL, risk REAL, topic TEXT NOT NULL DEFAULT '', tone TEXT NOT NULL DEFAULT '',
  provider TEXT, model TEXT, latency_ms INTEGER, delivered INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX decisions_at ON decisions(at);
CREATE TABLE usage (
  id INTEGER PRIMARY KEY, at INTEGER NOT NULL, provider TEXT NOT NULL, model TEXT NOT NULL, role TEXT NOT NULL,
  ok INTEGER NOT NULL, latency_ms INTEGER NOT NULL, tokens_in INTEGER NOT NULL DEFAULT 0, tokens_out INTEGER NOT NULL DEFAULT 0,
  estimated INTEGER NOT NULL DEFAULT 0, group_id INTEGER, error TEXT
);
CREATE INDEX usage_at ON usage(at);

CREATE TABLE activity (group_id INTEGER NOT NULL, hour INTEGER NOT NULL, n INTEGER NOT NULL, PRIMARY KEY (group_id, hour)) WITHOUT ROWID;
CREATE TABLE topics (group_id INTEGER NOT NULL, day INTEGER NOT NULL, topic TEXT NOT NULL, n INTEGER NOT NULL, PRIMARY KEY (group_id, day, topic)) WITHOUT ROWID;
CREATE TABLE feedback (
  id INTEGER PRIMARY KEY, at INTEGER NOT NULL, group_id INTEGER, sent_id INTEGER, signal TEXT NOT NULL, value REAL NOT NULL,
  category TEXT NOT NULL DEFAULT '', source TEXT NOT NULL
);
CREATE TABLE weights (
  group_id INTEGER NOT NULL, scope TEXT NOT NULL, key TEXT NOT NULL, up REAL NOT NULL DEFAULT 0, down REAL NOT NULL DEFAULT 0, plays INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (group_id, scope, key)
) WITHOUT ROWID;

CREATE TABLE content (
  id INTEGER PRIMARY KEY, kind TEXT NOT NULL, title TEXT NOT NULL DEFAULT '', body TEXT NOT NULL DEFAULT '', category TEXT NOT NULL DEFAULT 'random',
  source_id INTEGER, source_key TEXT, url TEXT, license TEXT NOT NULL DEFAULT '', attribution TEXT NOT NULL DEFAULT '',
  file TEXT, thumb TEXT, mime TEXT NOT NULL DEFAULT '', size INTEGER NOT NULL DEFAULT 0, width INTEGER, height INTEGER, duration REAL,
  sha256 TEXT, phash TEXT, tg_file_id TEXT,
  status TEXT NOT NULL DEFAULT 'pending', favorite INTEGER NOT NULL DEFAULT 0, rating INTEGER NOT NULL DEFAULT 0, resend INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL, sends INTEGER NOT NULL DEFAULT 0, last_sent INTEGER
);
CREATE INDEX content_kind ON content(kind, status);
CREATE UNIQUE INDEX content_key ON content(source_id, source_key) WHERE source_key IS NOT NULL;
CREATE TABLE sources (
  id INTEGER PRIMARY KEY, kind TEXT NOT NULL, name TEXT NOT NULL, config TEXT NOT NULL DEFAULT '{}', key_enc BLOB, key_hint TEXT NOT NULL DEFAULT '',
  enabled INTEGER NOT NULL DEFAULT 1, auto_approve INTEGER NOT NULL DEFAULT 0, priority INTEGER NOT NULL DEFAULT 5, category TEXT NOT NULL DEFAULT 'random',
  refresh_minutes INTEGER NOT NULL DEFAULT 360, last_run INTEGER, last_ok INTEGER, last_error TEXT, imported INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE imports (
  id INTEGER PRIMARY KEY, source_id INTEGER, url TEXT NOT NULL, status TEXT NOT NULL, error TEXT, content_id INTEGER, attempts INTEGER NOT NULL DEFAULT 1, at INTEGER NOT NULL,
  data TEXT NOT NULL DEFAULT '{}' -- the item as the source described it, for a retry
);

CREATE TABLE packs (id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE, title TEXT NOT NULL, added_at INTEGER NOT NULL);
CREATE TABLE stickers (
  id INTEGER PRIMARY KEY, pack_id INTEGER REFERENCES packs(id) ON DELETE CASCADE, name TEXT NOT NULL, uid TEXT UNIQUE, tg_file_id TEXT,
  format TEXT NOT NULL, file TEXT NOT NULL, emoji TEXT NOT NULL DEFAULT '', collection TEXT NOT NULL DEFAULT 'Custom', position INTEGER NOT NULL DEFAULT 0,
  tags TEXT NOT NULL DEFAULT '[]', emotions TEXT NOT NULL DEFAULT '[]', groups TEXT NOT NULL DEFAULT '[]',
  weight REAL NOT NULL DEFAULT 1, cooldown_min INTEGER NOT NULL DEFAULT 120, enabled INTEGER NOT NULL DEFAULT 1, favorite INTEGER NOT NULL DEFAULT 0,
  uses INTEGER NOT NULL DEFAULT 0, last_used INTEGER, added_at INTEGER NOT NULL
);

CREATE TABLE schedule (
  id INTEGER PRIMARY KEY, group_id INTEGER NOT NULL REFERENCES groups(id) ON DELETE CASCADE ON UPDATE CASCADE, kind TEXT NOT NULL, due_at INTEGER NOT NULL,
  status TEXT NOT NULL DEFAULT 'pending', auto INTEGER NOT NULL DEFAULT 1, content_id INTEGER, body TEXT NOT NULL DEFAULT '', note TEXT NOT NULL DEFAULT '', done_at INTEGER
);
CREATE INDEX schedule_due ON schedule(status, due_at);
CREATE TABLE rules (
  id INTEGER PRIMARY KEY, name TEXT NOT NULL, enabled INTEGER NOT NULL DEFAULT 1, position INTEGER NOT NULL DEFAULT 0, spec TEXT NOT NULL, created_at INTEGER NOT NULL
);
CREATE TABLE rule_fires (rule_id INTEGER NOT NULL REFERENCES rules(id) ON DELETE CASCADE, group_id INTEGER NOT NULL, at INTEGER NOT NULL);
CREATE INDEX rule_fires_at ON rule_fires(rule_id, group_id, at);
CREATE TABLE presets (id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE, personality TEXT NOT NULL, created_at INTEGER NOT NULL);

CREATE TABLE events (
  id INTEGER PRIMARY KEY, at INTEGER NOT NULL, level TEXT NOT NULL, kind TEXT NOT NULL, group_id INTEGER, message TEXT NOT NULL, data TEXT NOT NULL DEFAULT '{}'
);
CREATE INDEX events_at ON events(at);
CREATE TABLE metrics (at INTEGER PRIMARY KEY, cpu REAL NOT NULL, ram INTEGER NOT NULL, disk INTEGER NOT NULL);

-- Simulator only. `sim_outcomes` keeps the full decision behind every simulated message, silent ones included.
CREATE TABLE sim_outcomes (
  group_id INTEGER NOT NULL REFERENCES groups(id) ON DELETE CASCADE, tg_id INTEGER NOT NULL, sent_id INTEGER, data TEXT NOT NULL, PRIMARY KEY (group_id, tg_id)
) WITHOUT ROWID;
CREATE TABLE scenarios (id INTEGER PRIMARY KEY, name TEXT NOT NULL, data TEXT NOT NULL, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
-- Finished simulation runs and model battles.
CREATE TABLE sim_runs (id INTEGER PRIMARY KEY, at INTEGER NOT NULL, kind TEXT NOT NULL, data TEXT NOT NULL);
