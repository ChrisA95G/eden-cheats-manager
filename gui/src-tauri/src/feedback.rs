use crate::endpoints::Endpoint;
use reqwest::{redirect::Policy, Client, StatusCode};
use std::time::Duration;
use tauri::AppHandle;

#[tauri::command]
pub fn feedback_enabled(app: AppHandle) -> bool {
    Endpoint::Feedback.url(&app).is_some()
}

#[tauri::command]
pub async fn send_feedback(app: AppHandle, message: String) -> Result<(), String> {
    let url = Endpoint::Feedback
        .url(&app)
        .ok_or("The feedback inbox is not configured.")?;
    if message.trim().is_empty() || message.len() > 4096 {
        return Err("Enter a message of up to 4,096 UTF-8 bytes.".into());
    }
    let client = Client::builder()
        .timeout(Duration::from_secs(15))
        .redirect(Policy::none())
        .build()
        .map_err(|_| "Could not start the feedback request.")?;
    let response = client
        .post(url)
        .header(reqwest::header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .body(message)
        .send()
        .await
        .map_err(|_| "Could not confirm delivery. Your message is still here.")?;
    match response.status() {
        StatusCode::CREATED => Ok(()),
        StatusCode::PAYLOAD_TOO_LARGE => Err("Shorten your message to 4,096 UTF-8 bytes.".into()),
        _ => Err("The inbox did not confirm delivery. Your message is still here.".into()),
    }
}
