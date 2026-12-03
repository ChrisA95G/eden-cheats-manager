CREATE TABLE revisions (
    revision_id TEXT PRIMARY KEY,
    entry_id TEXT NOT NULL,
    version INTEGER NOT NULL,
    title_id TEXT NOT NULL,
    build_id TEXT NOT NULL,
    name TEXT NOT NULL,
    code TEXT NOT NULL,
    master_code TEXT,
    fingerprint TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'published' CHECK(status IN ('published','superseded','hidden','withdrawn')),
    reason TEXT NOT NULL DEFAULT '',
    terms_version TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE(entry_id, version)
);
CREATE UNIQUE INDEX current_revision ON revisions(entry_id) WHERE status = 'published';
CREATE INDEX code_matches ON revisions(fingerprint);
CREATE TABLE contributors (entry_id TEXT PRIMARY KEY, receipt_hash TEXT NOT NULL);
CREATE TABLE share_requests (
    token_hash TEXT PRIMARY KEY,
    payload_hash TEXT NOT NULL,
    outcome TEXT NOT NULL,
    revision_id TEXT NOT NULL REFERENCES revisions(revision_id)
);
CREATE TABLE changes (seq INTEGER PRIMARY KEY AUTOINCREMENT, revision_id TEXT NOT NULL REFERENCES revisions(revision_id));
CREATE TRIGGER revision_published AFTER INSERT ON revisions BEGIN
    INSERT INTO changes(revision_id) VALUES (NEW.revision_id);
END;
CREATE TRIGGER revision_changed AFTER UPDATE OF status, reason, name ON revisions BEGIN
    INSERT INTO changes(revision_id) VALUES (NEW.revision_id);
END;
CREATE TABLE install_requests (
    revision_id TEXT NOT NULL REFERENCES revisions(revision_id),
    token_hash TEXT NOT NULL,
    PRIMARY KEY (revision_id, token_hash)
);
