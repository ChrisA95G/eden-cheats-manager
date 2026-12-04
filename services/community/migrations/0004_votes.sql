CREATE TABLE votes (
    revision_id TEXT NOT NULL,
    token_hash TEXT NOT NULL,
    choice TEXT NOT NULL CHECK (choice IN ('up', 'down')),
    PRIMARY KEY (revision_id, token_hash),
    FOREIGN KEY (revision_id, token_hash) REFERENCES install_requests (revision_id, token_hash)
);
CREATE INDEX published_revisions_by_title ON revisions(title_id) WHERE status = 'published';
