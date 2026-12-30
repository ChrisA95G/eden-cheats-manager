use crate::cheat_identity::{
    custom_sections, fingerprint, installed_sections, map_sections, master_prefix,
};
use crate::cheats::{validate_cheat_target, validate_hex_id, MAX_CHEAT_BYTES};
use crate::cheatslips::{ensure_cheats_db, insert_custom};
use rusqlite::Connection;
use serde::Serialize;
use std::collections::HashSet;
use tauri::AppHandle;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheatFile {
    master_code: Option<String>,
    sections: Vec<ImportSection>,
}

#[derive(Debug, Serialize)]
struct ImportSection {
    name: String,
    content: String,
    #[serde(skip)]
    code: String,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct ImportResult {
    added: usize,
    skipped: usize,
}

// Preview and commit use the same section indices. Keep the master once until
// the user chooses which sections to save and whether to split the file.
#[tauri::command]
pub fn preview_cheat_import(content: String) -> Result<CheatFile, String> {
    if content.len() > MAX_CHEAT_BYTES || content.contains('\0') {
        return Err("Choose a text file up to 4 MB.".into());
    }
    let mut master_code = None;
    let sections = map_sections(&content, |name, lines, master, code| {
        if name.trim().is_empty() || code.is_empty() {
            return None;
        }
        if master_code.is_none() {
            master_code = master.map(str::to_owned);
        }
        Some(ImportSection {
            name: name.trim().to_owned(),
            content: lines.join("\n").trim().to_owned(),
            code: code.to_owned(),
        })
    });
    if sections.is_empty() {
        return Err("No cheats found. Each cheat needs a [name] followed by code.".into());
    }
    if sections.len() > 4096 {
        return Err("Choose a file with up to 4,096 cheats.".into());
    }
    if master_code
        .as_ref()
        .is_some_and(|code| code.len().saturating_mul(sections.len()) > 16 * MAX_CHEAT_BYTES)
    {
        return Err("The shared master code is too large for this many cheats.".into());
    }
    Ok(CheatFile {
        master_code,
        sections,
    })
}

#[tauri::command]
pub fn import_cheats(
    app: AppHandle,
    title_id: String,
    build_id: String,
    content: String,
    selected: Vec<usize>,
    pack_name: Option<String>,
) -> Result<ImportResult, String> {
    let file = preview_cheat_import(content)?;
    let mut conn = Connection::open(ensure_cheats_db(&app)?).map_err(|e| e.to_string())?;
    file.save(
        &mut conn,
        &title_id.to_ascii_uppercase(),
        &build_id.trim().to_ascii_uppercase(),
        &selected,
        pack_name.as_deref().map(str::trim),
    )
}

// Compare packs as whole files. An existing standalone code must never
// cause a requested pack to be saved with a missing member (or vice versa).
fn existing_codes(
    conn: &Connection,
    title: &str,
    build: &str,
    packs: bool,
) -> rusqlite::Result<Vec<Vec<String>>> {
    let mut query = conn.prepare(
        "SELECT content, custom FROM cheats WHERE title_id = ?1 AND build_id = ?2
         AND (pack_name IS NOT NULL) = ?3",
    )?;
    let rows = query.query_map(rusqlite::params![title, build, packs], |row| {
        let content: String = row.get(0)?;
        let custom: bool = row.get(1)?;
        Ok(if !packs && custom {
            custom_sections(title, build, &content)
                .into_iter()
                .filter_map(|s| s.fingerprint)
                .collect()
        } else {
            installed_sections(title, build, &content)
                .into_iter()
                .map(|s| s.fingerprint)
                .collect()
        })
    })?;
    rows.collect()
}

impl CheatFile {
    fn save(
        self,
        conn: &mut Connection,
        title: &str,
        build: &str,
        selected: &[usize],
        pack_name: Option<&str>,
    ) -> Result<ImportResult, String> {
        validate_hex_id(title)?;
        validate_hex_id(build)?;
        if let Some(name) = pack_name {
            validate_cheat_target(title, name, build)?;
            if name.chars().count() > 80
                || name.contains(['*', '?', '"', '<', '>', '|'])
                || name.ends_with('.')
                || name.chars().any(char::is_control)
            {
                return Err("Choose a pack name that can be used as a folder name.".into());
            }
        }
        if selected.is_empty() || selected.iter().any(|&i| i >= self.sections.len()) {
            return Err("Select at least one cheat from this file.".into());
        }
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        let mut existing =
            existing_codes(&tx, title, build, pack_name.is_some()).map_err(|e| e.to_string())?;
        let mut seen = HashSet::new();
        if pack_name.is_none() {
            seen.extend(existing.drain(..).flatten());
        }
        let master = self.master_code.as_deref();
        let prefix = master_prefix(master);
        let selection: HashSet<_> = selected.iter().copied().collect();
        let mut ids = Vec::new();
        let mut bodies = Vec::new();
        for (index, section) in self.sections.into_iter().enumerate() {
            if selection.contains(&index) {
                let id = fingerprint(title, build, master, &section.code);
                if seen.insert(id.clone()) {
                    ids.push(id);
                    bodies.push(section.content);
                }
            }
        }
        if existing.contains(&ids) {
            bodies.clear();
        }
        let added = bodies.len();
        if pack_name.is_some() && added > 0 {
            bodies = vec![bodies.join("\n\n")];
        }
        // A large shared master must not expand into an unbounded batch of copies.
        if prefix.len() * bodies.len() + bodies.iter().map(String::len).sum::<usize>()
            > MAX_CHEAT_BYTES
        {
            return Err(
                "Selected files exceed 4 MB. Select fewer cheats or keep them in a pack.".into(),
            );
        }
        for body in bodies {
            insert_custom(&tx, title, build, &format!("{prefix}{body}"), pack_name)?;
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(ImportResult {
            added,
            skipped: selected.len() - added,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cheatslips::migrate_cheats_db;

    const TITLE: &str = "01007300020FA000";
    const BUILD: &str = "4B159F0F7A360669";
    const FILE: &str = "\u{feff}[Credits]\r\n{Setup}\r\n04000000 aa000000 00000001\r\n\
        [First]\r\n04000000 00000004 00000002\r\n[Second]\r\n04000000 00000008 00000003\r\n\
        [Renamed]\r\n04000000  00000004 00000002 // same code\r\n[Empty]\r\n";

    fn catalog() -> (tempfile::NamedTempFile, Connection) {
        let path = tempfile::NamedTempFile::new().unwrap();
        let db = Connection::open(path.path()).unwrap();
        db.execute_batch("CREATE TABLE cheats (id INTEGER PRIMARY KEY, title_id TEXT, build_id TEXT,
            content TEXT, credits TEXT, custom INTEGER DEFAULT 0, api_fetched INTEGER DEFAULT 0, code_hash TEXT);
            INSERT INTO cheats (title_id, build_id, content) VALUES ('old', 'old', '[Old]');").unwrap();
        migrate_cheats_db(path.path()).unwrap();
        migrate_cheats_db(path.path()).unwrap();
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM cheats WHERE pack_name IS NULL",
                [],
                |r| r.get::<_, usize>(0)
            )
            .unwrap(),
            1
        );
        (path, db)
    }

    #[test]
    fn splits_selected_sections_with_shared_master_and_skips_duplicate_codes_per_build() {
        let (_path, mut db) = catalog();
        let file = preview_cheat_import(FILE.into()).unwrap();
        assert_eq!(file.sections.len(), 3);
        assert_eq!(file.sections[0].name, "First");
        assert_eq!(
            file.save(&mut db, TITLE, BUILD, &[2, 0], None).unwrap(),
            ImportResult {
                added: 1,
                skipped: 1
            }
        );
        let content: String = db
            .query_row(
                "SELECT content FROM cheats WHERE custom=1 AND pack_name IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let catalog = custom_sections(TITLE, BUILD, &content);
        assert_eq!(catalog.len(), 1);
        assert!(catalog[0]
            .content
            .starts_with("{Master Code}\n04000000 AA000000 00000001\n\n[First]"));
        assert_eq!(
            catalog[0].fingerprint.as_ref(),
            Some(&installed_sections(TITLE, BUILD, FILE)[0].fingerprint)
        );
        let save = |db: &mut Connection, build| {
            preview_cheat_import(FILE.into())
                .unwrap()
                .save(db, TITLE, build, &[0, 1], None)
                .unwrap()
        };
        assert_eq!(
            save(&mut db, BUILD),
            ImportResult {
                added: 1,
                skipped: 1
            }
        );
        assert_eq!(save(&mut db, "0000000000000000").added, 2);
    }

    #[test]
    fn pack_keeps_order_and_installs_once_even_if_a_member_is_already_available() {
        let (_path, mut db) = catalog();
        db.execute(
            "INSERT INTO cheats (title_id,build_id,content) VALUES (?1,?2,?3)",
            [TITLE, BUILD, FILE],
        )
        .unwrap();
        let save = |db: &mut Connection, pack| {
            preview_cheat_import(FILE.into())
                .unwrap()
                .save(db, TITLE, BUILD, &[1, 0], pack)
                .unwrap()
        };
        assert_eq!(save(&mut db, None).added, 0);
        assert_eq!(save(&mut db, Some("My pack")).added, 2);
        assert_eq!(save(&mut db, Some("My pack")).skipped, 2);
        let content: String = db
            .query_row(
                "SELECT content FROM cheats WHERE pack_name='My pack'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(content.matches("{Master Code}").count(), 1);
        assert!(!content.contains("Renamed"));
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().to_str().unwrap();
        crate::cheats::write_cheat_pc(dir, TITLE, "My pack", BUILD, &content, false).unwrap();
        let installed =
            crate::cheats::list_installed_cheats_pc(dir.into(), TITLE.into(), Some(TITLE.into()))
                .unwrap();
        assert_eq!(installed.len(), 1);
        assert_eq!(
            installed[0]
                .sections
                .iter()
                .map(|s| s.name.as_str())
                .collect::<Vec<_>>(),
            ["First", "Second"]
        );
        crate::cheats::delete_cheat_pc(dir.into(), TITLE.into(), "My pack".into(), BUILD.into())
            .unwrap();
        assert!(!root.path().join(TITLE).join("My pack").exists());
    }

    #[test]
    fn rejects_invalid_files_and_rolls_back_partial_imports() {
        for content in [
            "notes",
            "[Empty]\n# comment",
            "{Master}\n20000000",
            "[Bad]\n\0",
        ] {
            assert!(preview_cheat_import(content.into()).is_err());
        }
        let (_path, mut db) = catalog();
        let save = |db: &mut Connection, selected: &[usize], pack| {
            preview_cheat_import(FILE.into())
                .unwrap()
                .save(db, TITLE, BUILD, selected, pack)
        };
        assert!(save(&mut db, &[], None).is_err());
        assert!(save(&mut db, &[0, 3], None).is_err());
        assert!(save(&mut db, &[0], Some("../bad")).is_err());
        db.execute_batch("CREATE TRIGGER stop BEFORE INSERT ON cheats WHEN new.content LIKE '%[Second]%' BEGIN SELECT RAISE(FAIL,'stop'); END;").unwrap();
        assert!(save(&mut db, &[0, 1], None).is_err());
        assert_eq!(
            db.query_row("SELECT count(*) FROM cheats WHERE custom=1", [], |row| {
                row.get::<_, usize>(0)
            })
            .unwrap(),
            0
        );
    }
}
