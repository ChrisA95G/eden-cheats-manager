use reqwest::{redirect::Policy, Client, Response, Url};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::Duration;
use tauri::{AppHandle, Manager};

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

#[tauri::command]
pub fn community_catalog(app: AppHandle, title_id: String) -> Result<Vec<Revision>, String> {
    let service = Service::open(&app)?;
    let mut stmt = service
        .db
        .prepare("SELECT data FROM catalog WHERE title=? ORDER BY revision")
        .map_err(msg)?;
    let rows = stmt
        .query_map([title_id], |r| r.get::<_, String>(0))
        .map_err(msg)?;
    rows.map(|row| serde_json::from_str(&row.map_err(msg)?).map_err(msg))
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
