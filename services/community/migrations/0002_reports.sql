CREATE TABLE reports (
    id INTEGER PRIMARY KEY,
    revision_id TEXT NOT NULL REFERENCES revisions(revision_id),
    token_hash TEXT UNIQUE NOT NULL,
    category TEXT NOT NULL CHECK(category IN ('damage','misleading','rights','other')),
    note TEXT NOT NULL,
    received_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    alerted_at TEXT
);
CREATE INDEX serious_reports_pending ON reports(id) WHERE category='damage' AND alerted_at IS NULL;
