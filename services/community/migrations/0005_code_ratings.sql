CREATE TABLE code_ratings (
    title_id TEXT NOT NULL,
    fingerprint TEXT NOT NULL,
    token_hash TEXT NOT NULL,
    choice TEXT CHECK (choice IN ('up','down')),
    PRIMARY KEY (title_id, fingerprint, token_hash)
);

INSERT OR REPLACE INTO code_ratings (title_id,fingerprint,token_hash,choice)
SELECT r.title_id,r.fingerprint,i.token_hash,v.choice
FROM install_requests i JOIN revisions r USING (revision_id)
LEFT JOIN votes v USING (revision_id,token_hash)
ORDER BY v.choice IS NOT NULL,r.version;

CREATE TRIGGER register_shared_install AFTER INSERT ON install_requests BEGIN
    INSERT OR IGNORE INTO code_ratings (title_id,fingerprint,token_hash)
    SELECT title_id,fingerprint,NEW.token_hash FROM revisions WHERE revision_id=NEW.revision_id;
END;
