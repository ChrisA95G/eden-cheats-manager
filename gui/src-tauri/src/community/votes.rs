use super::{decode, msg, validate_hex_id, Revision, Service};
use crate::cheats::InstalledFile;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use tauri::AppHandle;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Choice {
    Up,
    Down,
}

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rating {
    fingerprint: String,
    pub(super) up: u64,
    pub(super) down: u64,
    pub(super) choice: Option<Choice>,
    #[serde(skip_deserializing)]
    pub(super) can_vote: bool,
}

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

// Include community installs made before EDC started recording fingerprints.
fn local_codes(db: &Connection, title: &str) -> Result<HashMap<String, bool>, String> {
    let mut codes = HashMap::new();
    let mut stmt = db
        .prepare(
            "SELECT c.data, EXISTS(SELECT 1 FROM installs i WHERE i.revision=c.revision)
        FROM catalog c WHERE c.title=?",
        )
        .map_err(msg)?;
    let rows = stmt
        .query_map([title], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?))
        })
        .map_err(msg)?;
    for row in rows {
        let (data, installed) = row.map_err(msg)?;
        let revision: Revision = serde_json::from_str(&data).map_err(msg)?;
        *codes.entry(revision.fingerprint()).or_default() |= installed;
    }
    let mut stmt = db
        .prepare("SELECT fingerprint FROM installed_codes WHERE title=?")
        .map_err(msg)?;
    for id in stmt.query_map([title], |r| r.get(0)).map_err(msg)? {
        codes.insert(id.map_err(msg)?, true);
    }
    Ok(codes)
}

#[tauri::command]
pub async fn community_ratings(app: AppHandle, title_id: String) -> Result<Vec<Rating>, String> {
    ratings(&mut Service::open(&app)?, &title_id).await
}

pub(super) async fn ratings(service: &mut Service, title: &str) -> Result<Vec<Rating>, String> {
    validate_hex_id(title)?;
    let title = title.to_ascii_uppercase();
    let key = voting_key(&service.db, &title)?;
    let rows: Vec<Rating> = decode(
        service
            .client
            .post(service.url(&format!("v2/ratings/{title}"))?)
            .json(&serde_json::json!({"token":key}))
            .send()
            .await,
    )
    .await?;
    let mut result: HashMap<_, _> = rows
        .into_iter()
        .map(|r| (r.fingerprint.clone(), r))
        .collect();
    for (fingerprint, installed) in local_codes(&service.db, &title)? {
        result
            .entry(fingerprint.clone())
            .or_insert_with(|| Rating {
                fingerprint,
                ..Rating::default()
            })
            .can_vote = installed;
    }
    Ok(result.into_values().collect())
}

#[tauri::command]
pub async fn community_vote(
    app: AppHandle,
    title_id: String,
    fingerprint: String,
    choice: Option<Choice>,
    installed_file: Option<InstalledFile>,
) -> Result<Rating, String> {
    #[cfg(not(target_os = "android"))]
    if let Some(file) = &installed_file {
        if file.destination != crate::settings::get_settings(app.clone()).pc_load_dir {
            return Err("The install folder changed. Refresh the installed list.".into());
        }
    }
    cast(
        &mut Service::open(&app)?,
        &title_id,
        &fingerprint,
        choice,
        installed_file.as_ref(),
    )
    .await
}

pub(super) async fn cast(
    service: &mut Service,
    title: &str,
    id: &str,
    choice: Option<Choice>,
    installed_file: Option<&InstalledFile>,
) -> Result<Rating, String> {
    validate_hex_id(title)?;
    if local_codes(&service.db, title)?.get(id) != Some(&true) {
        let file = installed_file.ok_or("Install this cheat to vote.")?;
        if !file.contains_code(title, id)? {
            return Err("The installed file no longer contains this code.".into());
        }
        record_install(&service.db, title, id)?;
    }
    let key = voting_key(&service.db, title)?;
    let url = service.url(&format!("v2/votes/{title}/{id}"))?;
    let body = serde_json::json!({"choice":choice,"token":key});
    let client = service.client.clone();
    let send = || client.post(url.clone()).json(&body).send();
    let mut response = send().await;
    if matches!(&response, Ok(r) if r.status()==reqwest::StatusCode::FORBIDDEN) {
        // Provided cheats install offline. Register that completed install on the first vote.
        let _: serde_json::Value = decode(
            service
                .client
                .post(service.url(&format!("v2/installs/{title}/{id}"))?)
                .json(&serde_json::json!({"token":key}))
                .send()
                .await,
        )
        .await?;
        response = send().await;
    }
    let mut rating: Rating = decode(response).await?;
    rating.can_vote = true;
    Ok(rating)
}
