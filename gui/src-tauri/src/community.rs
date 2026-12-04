use crate::cheats::validate_hex_id;
use reqwest::{redirect::Policy, Client, Response, Url};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::Duration;
use tauri::{AppHandle, Manager};

pub mod votes;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS catalog (revision TEXT PRIMARY KEY, title TEXT NOT NULL, data TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS catalog_by_title ON catalog(title);
CREATE TABLE IF NOT EXISTS position (id INTEGER PRIMARY KEY CHECK(id=1), seq INTEGER NOT NULL);
INSERT OR IGNORE INTO position VALUES (1,0);
CREATE TABLE IF NOT EXISTS submissions (payload TEXT PRIMARY KEY, token TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS receipts (entry TEXT PRIMARY KEY, receipt TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS sync_time (id INTEGER PRIMARY KEY CHECK(id=1), updated INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS installs (revision TEXT NOT NULL, destination TEXT NOT NULL, title TEXT NOT NULL,
    build TEXT NOT NULL, name TEXT NOT NULL, digest TEXT NOT NULL, entry TEXT NOT NULL,
    PRIMARY KEY(revision,destination,title,build,name));
CREATE TABLE IF NOT EXISTS notices (revision TEXT PRIMARY KEY, reason TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS installed_codes (title TEXT NOT NULL, fingerprint TEXT NOT NULL, PRIMARY KEY(title,fingerprint));
CREATE TABLE IF NOT EXISTS voting_keys (title TEXT PRIMARY KEY, token TEXT NOT NULL);
";

fn hash(bytes: impl AsRef<[u8]>) -> String {
    hex::encode(Sha256::digest(bytes))
}
fn msg(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn endpoint(app: &AppHandle) -> Option<Url> {
    let source = std::env::var("EDC_COMMUNITY_URL")
        .ok()
        .or_else(|| option_env!("EDC_COMMUNITY_URL").map(str::to_owned))
        .or_else(|| {
            crate::updates::is_beta(&app.package_info().version)
                .then(|| "https://edc-community-beta.saluix.workers.dev/".to_owned())
        })?;
    let url = Url::parse(source.trim()).ok()?;
    let local = matches!(
        url.host_str(),
        Some("localhost" | "127.0.0.1" | "[::1]" | "10.0.2.2")
    );
    (url.host().is_some()
        && (url.scheme() == "https" || (url.scheme() == "http" && local))
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
        && url.path() == "/")
        .then_some(url)
}

#[tauri::command]
pub fn community_enabled(app: AppHandle) -> bool {
    endpoint(&app).is_some()
}

struct Service {
    base: Url,
    client: Client,
    db: Connection,
}

impl Service {
    fn open(app: &AppHandle) -> Result<Self, String> {
        let base = endpoint(app).ok_or("Community sharing is not configured.")?;
        let dir = app.path().app_data_dir().map_err(msg)?;
        std::fs::create_dir_all(&dir).map_err(msg)?;
        let db = Connection::open(dir.join(format!("community-{}.sqlite", hash(base.as_str()))))
            .map_err(msg)?;
        db.busy_timeout(Duration::from_secs(5)).map_err(msg)?;
        db.execute_batch(SCHEMA).map_err(msg)?;
        let client = Client::builder()
            .timeout(Duration::from_secs(15))
            .redirect(Policy::none())
            .build()
            .map_err(msg)?;
        Ok(Self { base, client, db })
    }

    fn url(&self, path: &str) -> Result<Url, String> {
        self.base.join(path).map_err(msg)
    }
}

async fn decode<T: DeserializeOwned>(
    response: Result<Response, reqwest::Error>,
) -> Result<T, String> {
    let response =
        response.map_err(|_| "Could not reach the community service. Reconnect and try again.")?;
    if !response.status().is_success() {
        let data = response
            .json::<serde_json::Value>()
            .await
            .unwrap_or_default();
        return Err(data["error"]
            .as_str()
            .unwrap_or("The community service could not complete the request.")
            .into());
    }
    response
        .json()
        .await
        .map_err(|_| "Invalid community service response.".into())
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Code {
    pub title_id: String,
    pub build_id: String,
    pub name: String,
    pub code: String,
    pub master_code: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Revision {
    entry_id: String,
    revision_id: String,
    #[serde(flatten)]
    code: Code,
}

impl Revision {
    fn fingerprint(&self) -> String {
        crate::cheat_identity::fingerprint(
            &self.code.title_id,
            &self.code.build_id,
            self.code.master_code.as_deref(),
            &self.code.code,
        )
    }

    fn content(&self) -> String {
        let master = self
            .code
            .master_code
            .as_ref()
            .map(|m| format!("{{Master Code}}\n{m}\n\n"))
            .unwrap_or_default();
        format!("{master}[{}]\n{}", self.code.name, self.code.code)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShareResult {
    outcome: String,
    entry_id: String,
    revision_id: String,
    status: String,
    reason: String,
    receipt: Option<String>,
    #[serde(skip_deserializing)]
    local_request: String,
}

#[tauri::command]
pub async fn community_share(
    app: AppHandle,
    code: Code,
    rights: bool,
    terms_version: String,
) -> Result<ShareResult, String> {
    publish(&mut Service::open(&app)?, code, rights, terms_version).await
}

async fn publish(
    service: &mut Service,
    code: Code,
    rights: bool,
    terms_version: String,
) -> Result<ShareResult, String> {
    if !rights {
        return Err("Confirm you have the right to distribute this code.".into());
    }
    let mut body = serde_json::to_value(code).map_err(msg)?;
    body["termsVersion"] = terms_version.into();
    body["rights"] = rights.into();
    let payload = hash(serde_json::to_vec(&body).map_err(msg)?);
    let token: String = service
        .db
        .query_row(
            "INSERT INTO submissions(payload,token) VALUES (?,lower(hex(randomblob(32))))
        ON CONFLICT(payload) DO UPDATE SET payload=excluded.payload RETURNING token",
            [&payload],
            |r| r.get(0),
        )
        .map_err(msg)?;
    body["retryToken"] = token.clone().into();
    let mut result: ShareResult = decode(
        service
            .client
            .post(service.url("v1/shares")?)
            .json(&body)
            .send()
            .await,
    )
    .await?;
    if let Some(receipt) = &result.receipt {
        service
            .db
            .execute(
                "INSERT OR REPLACE INTO receipts VALUES (?,?)",
                params![result.entry_id, receipt],
            )
            .map_err(msg)?;
    }
    result.local_request = token;
    Ok(result)
}

// The form acknowledges delivery after receiving the result. Losing the remote
// response or restarting before delivery must keep the original private token.
#[tauri::command]
pub fn community_ack_share(app: AppHandle, local_request: String) -> Result<(), String> {
    Service::open(&app)?
        .db
        .execute("DELETE FROM submissions WHERE token=?", [local_request])
        .map_err(msg)?;
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Change {
    seq: i64,
    revision_id: String,
    status: String,
    reason: String,
}

#[tauri::command]
pub async fn community_sync(app: AppHandle) -> Result<(), String> {
    sync(&mut Service::open(&app)?).await
}

async fn sync(service: &mut Service) -> Result<(), String> {
    loop {
        let cursor: i64 = service
            .db
            .query_row("SELECT seq FROM position WHERE id=1", [], |r| r.get(0))
            .map_err(msg)?;
        let url = service.url(&format!("v1/changes?after={cursor}"))?;
        let rows: Vec<serde_json::Value> = decode(service.client.get(url).send().await).await?;
        if rows.is_empty() {
            break;
        }
        let tx = service
            .db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(msg)?;
        let current: i64 = tx
            .query_row("SELECT seq FROM position WHERE id=1", [], |r| r.get(0))
            .map_err(msg)?;
        if current != cursor {
            continue;
        }
        let mut last = cursor;
        for row in &rows {
            let change: Change = serde_json::from_value(row.clone()).map_err(msg)?;
            if change.seq <= last {
                return Err("Invalid community catalog position.".into());
            }
            last = change.seq;
            if change.status == "published" {
                let revision: Revision = serde_json::from_value(row.clone()).map_err(msg)?;
                tx.execute(
                    "INSERT OR REPLACE INTO catalog VALUES (?,?,?)",
                    params![
                        change.revision_id,
                        revision.code.title_id,
                        serde_json::to_string(&revision).map_err(msg)?
                    ],
                )
                .map_err(msg)?;
                tx.execute(
                    "DELETE FROM notices WHERE revision=?",
                    [&change.revision_id],
                )
                .map_err(msg)?;
            } else if matches!(
                change.status.as_str(),
                "hidden" | "withdrawn" | "superseded"
            ) {
                tx.execute(
                    "DELETE FROM catalog WHERE revision=?",
                    [&change.revision_id],
                )
                .map_err(msg)?;
                if change.status != "superseded" {
                    tx.execute("INSERT OR REPLACE INTO notices SELECT DISTINCT revision,? FROM installs WHERE revision=?",params![change.reason,change.revision_id]).map_err(msg)?;
                }
            } else {
                return Err("Unknown community revision status.".into());
            }
        }
        tx.execute("UPDATE position SET seq=? WHERE id=1", [last])
            .map_err(msg)?;
        tx.commit().map_err(msg)?;
        if rows.len() < 50 {
            break;
        }
    }
    service
        .db
        .execute(
            "INSERT OR REPLACE INTO sync_time VALUES (1,unixepoch())",
            [],
        )
        .map_err(msg)?;
    Ok(())
}

#[derive(Serialize)]
pub struct CatalogRevision {
    #[serde(flatten)]
    revision: Revision,
    fingerprint: String,
}

#[tauri::command]
pub fn community_catalog(app: AppHandle, title_id: String) -> Result<Vec<CatalogRevision>, String> {
    let service = Service::open(&app)?;
    let mut stmt = service
        .db
        .prepare("SELECT data FROM catalog WHERE title=? ORDER BY revision")
        .map_err(msg)?;
    let rows = stmt
        .query_map([title_id], |r| r.get::<_, String>(0))
        .map_err(msg)?;
    rows.map(|row| {
        let revision: Revision = serde_json::from_str(&row.map_err(msg)?).map_err(msg)?;
        Ok(CatalogRevision {
            fingerprint: revision.fingerprint(),
            revision,
        })
    })
    .collect()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogStatus {
    notices: Vec<String>,
    last_sync: Option<i64>,
}

#[tauri::command]
pub fn community_status(app: AppHandle) -> Result<CatalogStatus, String> {
    let service = Service::open(&app)?;
    let mut stmt = service.db.prepare("SELECT DISTINCT i.name,i.build,n.reason FROM notices n JOIN installs i USING(revision) ORDER BY i.name,i.build").map_err(msg)?;
    let rows = stmt
        .query_map([], |r| {
            Ok(format!(
                "{} (build {}) — {}",
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?
            ))
        })
        .map_err(msg)?;
    let notices = rows.collect::<Result<Vec<_>, _>>().map_err(msg)?;
    let last_sync = service
        .db
        .query_row("SELECT updated FROM sync_time WHERE id=1", [], |row| {
            row.get(0)
        })
        .optional()
        .map_err(msg)?;
    Ok(CatalogStatus { notices, last_sync })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallTarget {
    title_id: String,
    cheat_name: String,
    destination: String,
    replace: bool,
}

#[tauri::command]
pub async fn community_install(
    app: AppHandle,
    shown: Revision,
    target: InstallTarget,
) -> Result<(), String> {
    let mut service = Service::open(&app)?;
    install_verified(&mut service, &shown, &target, |content| {
        write_target(&app, &target, &shown.code.build_id, content)
    })
    .await
}

fn write_target(
    app: &AppHandle,
    target: &InstallTarget,
    build: &str,
    content: &str,
) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        let _ = app;
        crate::android_native::install_cheat_android_native(
            target.title_id.clone(),
            target.cheat_name.clone(),
            build.to_owned(),
            content.to_owned(),
            target.destination.clone(),
            target.replace,
        )
    }
    #[cfg(not(target_os = "android"))]
    {
        if crate::settings::get_settings(app.clone()).pc_load_dir != target.destination {
            return Err("The install folder changed. Review the destination again.".into());
        }
        crate::cheats::write_cheat_pc(
            &target.destination,
            &target.title_id,
            &target.cheat_name,
            build,
            content,
            target.replace,
        )
    }
}

#[tauri::command]
pub fn install_provided(
    app: AppHandle,
    title_id: String,
    entry_id: i64,
    section_index: usize,
    fingerprint: String,
    target: InstallTarget,
) -> Result<(), String> {
    validate_hex_id(&title_id)?;
    let path = crate::cheatslips::ensure_cheats_db(&app)?;
    let source = Connection::open(path).map_err(msg)?;
    let (build, content): (String, String) = source
        .query_row(
            "SELECT build_id,content FROM cheats WHERE id=? AND title_id=? AND custom=0",
            params![entry_id, target.title_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(msg)?
        .ok_or("Refresh the cheat list and try again.")?;
    let section = crate::cheat_identity::provided_sections(&title_id, &build, &content)
        .into_iter()
        .nth(section_index)
        .filter(|s| s.fingerprint.as_deref() == Some(&fingerprint))
        .ok_or("This cheat changed. Refresh the list and try again.")?;
    let mut service = Service::open(&app)?;
    let tx = service
        .db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(msg)?;
    votes::record_install(&tx, &title_id, &fingerprint)?;
    write_target(&app, &target, &build.to_ascii_uppercase(), &section.content)?;
    tx.commit().map_err(msg)
}

async fn verify_revision(
    service: &mut Service,
    shown: &Revision,
    token: &str,
) -> Result<(), String> {
    let url = service.url(&format!("v1/install/{}", shown.revision_id))?;
    let available: Revision = decode(
        service
            .client
            .post(url)
            .json(&serde_json::json!({"token":token}))
            .send()
            .await,
    )
    .await?;
    if &available != shown {
        return Err("This cheat changed. Refresh the catalog and review it again.".into());
    }
    Ok(())
}

async fn install_verified(
    service: &mut Service,
    shown: &Revision,
    target: &InstallTarget,
    write: impl FnOnce(&str) -> Result<(), String>,
) -> Result<(), String> {
    validate_hex_id(&shown.code.title_id)?;
    crate::cheats::validate_cheat_target(
        &target.title_id,
        &target.cheat_name,
        &shown.code.build_id,
    )?;
    let token = votes::voting_key(&service.db, &shown.code.title_id)?;
    verify_revision(service, shown, &token).await?;
    let content = shown.content();
    let tx = service
        .db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(msg)?;
    // A sync may have recorded a withdrawal or correction during the online check.
    let cached: Option<String> = tx
        .query_row(
            "SELECT data FROM catalog WHERE revision=?",
            [&shown.revision_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(msg)?;
    if cached.as_deref() != Some(&serde_json::to_string(shown).map_err(msg)?) {
        return Err("Refresh the catalog and review the current revision.".into());
    }
    tx.execute("INSERT OR REPLACE INTO installs(revision,destination,title,build,name,digest,entry) VALUES (?,?,?,?,?,?,?)",
        params![shown.revision_id,target.destination,target.title_id,shown.code.build_id,target.cheat_name,hash(content.as_bytes()),shown.entry_id]).map_err(msg)?;
    votes::record_install(&tx, &shown.code.title_id, &shown.fingerprint())?;
    write(&content)?;
    tx.commit().map_err(msg)
}

#[tauri::command]
pub async fn community_report(
    app: AppHandle,
    revision_id: String,
    category: String,
    note: String,
    token: String,
) -> Result<(), String> {
    if revision_id.len() != 36
        || !revision_id
            .bytes()
            .all(|b| b.is_ascii_hexdigit() || b == b'-')
    {
        return Err("Invalid community revision.".into());
    }
    let service = Service::open(&app)?;
    let url = service.url(&format!("v1/reports/{revision_id}"))?;
    let _: serde_json::Value = decode(
        service
            .client
            .post(url)
            .json(&serde_json::json!({ "category":category,"note":note,"token":token }))
            .send()
            .await,
    )
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // npm run test:desktop in services/community starts an isolated Worker and D1.
    #[test]
    #[ignore = "requires the local community Worker test fixture"]
    fn worker_to_desktop_install() {
        let base = Url::parse(&std::env::var("EDC_COMMUNITY_TEST_URL").unwrap()).unwrap();
        assert!(matches!(
            base.host_str(),
            Some("localhost" | "127.0.0.1" | "[::1]")
        ));
        let mut service = Service {
            base,
            client: Client::new(),
            db: Connection::open_in_memory().unwrap(),
        };
        service.db.execute_batch(SCHEMA).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let code = Code {
            title_id: "0100000000000042".into(),
            build_id: "B000000000000042".into(),
            name: "Local round trip".into(),
            code: "04000000 00000000 00000001".into(),
            master_code: Some("04000000 00000004 00000002".into()),
        };
        tauri::async_runtime::block_on(async {
            let created = publish(&mut service, code.clone(), true, "1".into())
                .await
                .unwrap();
            assert!(created.receipt.is_some());
            let mut renamed = code.clone();
            renamed.name = "Same code".into();
            let duplicate = publish(&mut service, renamed, true, "1".into())
                .await
                .unwrap();
            assert_eq!(duplicate.entry_id, created.entry_id);
            assert!(duplicate.receipt.is_none());
            sync(&mut service).await.unwrap();
            let cached: String = service
                .db
                .query_row(
                    "SELECT data FROM catalog WHERE revision=?",
                    [&created.revision_id],
                    |r| r.get(0),
                )
                .unwrap();
            let revision: Revision = serde_json::from_str(&cached).unwrap();
            let target = InstallTarget {
                title_id: code.title_id.clone(),
                cheat_name: code.name.clone(),
                destination: dir.path().to_str().unwrap().into(),
                replace: false,
            };
            let id = &revision.fingerprint();
            let rating = votes::ratings(&mut service, &code.title_id)
                .await
                .unwrap()
                .pop()
                .unwrap();
            assert!(!rating.can_vote);
            assert_eq!(rating.up, 0);
            let failure = install_verified(&mut service, &revision, &target, |_| {
                Err("Write failed".into())
            })
            .await;
            assert_eq!(failure.unwrap_err(), "Write failed");
            assert!(votes::cast(
                &mut service,
                &code.title_id,
                id,
                Some(votes::Choice::Up),
                None
            )
            .await
            .is_err());
            install_verified(&mut service, &revision, &target, |text| {
                crate::cheats::write_cheat_pc(
                    &target.destination,
                    &target.title_id,
                    &target.cheat_name,
                    &code.build_id,
                    text,
                    false,
                )
            })
            .await
            .unwrap();
            let file = dir
                .path()
                .join(&target.title_id)
                .join(&target.cheat_name)
                .join("cheats")
                .join(format!("{}.txt", code.build_id));
            let bytes = std::fs::read(&file).unwrap();
            assert_eq!(bytes,b"{Master Code}\n04000000 00000004 00000002\n\n[Local round trip]\n04000000 00000000 00000001");
            let digest: String = service
                .db
                .query_row(
                    "SELECT digest FROM installs WHERE revision=?",
                    [&created.revision_id],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(digest, hash(&bytes));
            // Simulate an existing beta install whose one-off token wasn't retained.
            service.db.execute("DELETE FROM voting_keys", []).unwrap();
            let up = Some(votes::Choice::Up);
            let down = Some(votes::Choice::Down);
            for (choice, yes, no) in [(up, 1, 0), (up, 1, 0), (down, 0, 1), (None, 0, 0)] {
                let rating = votes::cast(&mut service, &code.title_id, id, choice, None)
                    .await
                    .unwrap();
                assert_eq!((rating.up, rating.down, rating.choice), (yes, no, choice));
                let read = votes::ratings(&mut service, &code.title_id)
                    .await
                    .unwrap()
                    .pop()
                    .unwrap();
                assert!(read.can_vote);
                assert_eq!(read.choice, choice);
            }
            // This profile has a pre-existing, renamed cheat and no install history.
            let mut reader = Service {
                base: service.base.clone(),
                db: Connection::open_in_memory().unwrap(),
                client: Client::new(),
            };
            reader.db.execute_batch(SCHEMA).unwrap();
            let legacy = crate::cheats::InstalledFile {
                title_id: code.title_id.clone(),
                build_id: code.build_id.clone(),
                cheat_name: "Old pack".into(),
                destination: target.destination.clone(),
            };
            let legacy_dir = dir
                .path()
                .join(&legacy.title_id)
                .join(&legacy.cheat_name)
                .join("cheats");
            std::fs::create_dir_all(&legacy_dir).unwrap();
            let legacy_file = legacy_dir.join(format!("{}.txt", legacy.build_id));
            let contents =
                "{Setup}\n04000000 00000004 00000002\n[Catalog name]\n04000000 00000000 00000001";
            std::fs::write(&legacy_file, contents.replace("00000002", "00000003")).unwrap();
            assert!(
                votes::cast(&mut reader, &code.title_id, id, up, Some(&legacy))
                    .await
                    .is_err()
            );
            assert!(votes::cast(&mut reader, &code.title_id, id, up, None)
                .await
                .is_err());
            std::fs::write(&legacy_file, contents).unwrap();
            votes::cast(&mut reader, &code.title_id, id, up, Some(&legacy))
                .await
                .unwrap();
            assert_eq!(std::fs::read_to_string(&legacy_file).unwrap(), contents);
            let rows = votes::ratings(&mut service, &code.title_id).await.unwrap();
            assert_eq!(rows.len(), 1);
            assert_eq!((rows[0].up, rows[0].choice), (1, None));
            service.base = Url::parse("http://127.0.0.1:0/").unwrap();
            assert!(
                install_verified(&mut service, &revision, &target, |_| panic!(
                    "offline write"
                ))
                .await
                .is_err()
            );
            assert_eq!(std::fs::read(file).unwrap(), bytes);
        });
    }
}
