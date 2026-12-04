use super::msg;
use rusqlite::{params, Connection};

pub(super) fn voting_key(db: &Connection, title: &str) -> Result<String, String> {
    db.execute(
        "INSERT OR IGNORE INTO voting_keys VALUES (?, lower(hex(randomblob(32))))",
        [title],
    )
    .map_err(msg)?;
    db.query_row(
        "SELECT token FROM voting_keys WHERE title=?",
        [title],
        |row| row.get(0),
    )
    .map_err(msg)
}

pub(super) fn record_install(
    db: &Connection,
    title: &str,
    fingerprint: &str,
) -> Result<(), String> {
    db.execute(
        "INSERT OR IGNORE INTO installed_codes VALUES (?,?)",
        params![title, fingerprint],
    )
    .map_err(msg)?;
    Ok(())
}
