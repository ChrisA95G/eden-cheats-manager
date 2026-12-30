use super::*;
use serde_json::json;

fn release(tag: &str) -> serde_json::Value {
    json!({"tag_name": tag, "draft": false, "prerelease": false, "body": "Release notes",
        "assets": [{"name": "eden-cheats-manager.apk", "state": "uploaded", "size": 12345}]})
}

fn select(data: serde_json::Value, current: &str) -> Result<Option<AvailableUpdate>, String> {
    select_release(
        &serde_json::to_vec(&data).unwrap(),
        &Version::parse(current).unwrap(),
        UpdateTarget::Android,
    )
}

#[test]
fn newer_release_returns_normalized_version_notes_and_project_url() {
    for tag in ["v0.10.0", "0.10.0"] {
        let update = select(release(tag), "0.2.1").unwrap().unwrap();
        assert_eq!(update.version, "0.10.0");
        assert_eq!(update.notes, "Release notes");
        assert_eq!(
            update.release_url,
            format!("https://github.com/ChrisA95G/eden-cheats-manager/releases/tag/{tag}")
        );
        assert_eq!(
            serde_json::to_value(UpdateCheck {
                current_version: "0.2.1".into(),
                available: Some(update)
            })
            .unwrap()["available"]["releaseUrl"],
            format!("https://github.com/ChrisA95G/eden-cheats-manager/releases/tag/{tag}")
        );
    }
}

#[test]
fn same_older_and_build_metadata_only_changes_do_not_offer_updates() {
    for (tag, current) in [
        ("v0.2.1", "0.2.1"),
        ("v0.2.0", "0.2.1"),
        ("v0.2.1", "0.10.0"),
        ("v0.2.1+new", "0.2.1"),
        ("v0.2.1+zzz", "0.2.1+aaa"),
    ] {
        assert!(
            select(release(tag), current).unwrap().is_none(),
            "{tag} vs {current}"
        );
    }
}

#[test]
fn drafts_and_prereleases_are_ignored_even_if_the_tag_looks_stable() {
    for flag in ["draft", "prerelease"] {
        let mut data = release("v0.3.0");
        data[flag] = json!(true);
        data["assets"] = json!([]);
        assert!(select(data, "0.2.1").unwrap().is_none());
    }
    assert!(select(release("v0.3.0-rc.1"), "0.2.1").unwrap().is_none());
    assert!(select(release("v0.3.0"), "0.3.0-rc.1").unwrap().is_some());
}

#[test]
fn release_without_notes_is_valid() {
    let mut data = release("v0.3.0");
    data["body"] = serde_json::Value::Null;
    assert_eq!(select(data.clone(), "0.2.1").unwrap().unwrap().notes, "");
    data.as_object_mut().unwrap().remove("body");
    assert_eq!(select(data, "0.2.1").unwrap().unwrap().notes, "");
}

#[test]
fn malformed_metadata_is_an_error_rather_than_no_update() {
    for data in [
        json!({}),
        json!({"message": "API rate limit exceeded"}),
        release("latest"),
        release("v0.3"),
        release("v0.3.0/other"),
    ] {
        assert!(select(data, "0.2.1").is_err());
    }
    assert!(select_release(b"not JSON", &Version::new(0, 2, 1), UpdateTarget::Android).is_err());
}

#[test]
fn installation_mapping_preserves_the_installer_and_architecture() {
    for arch in ["arm", "aarch64", "x86", "x86_64"] {
        assert_eq!(
            UpdateTarget::for_installation("android", arch, None).unwrap(),
            UpdateTarget::Android
        );
    }
    for (os, bundle, expected) in [
        ("windows", BundleType::Nsis, UpdateTarget::WindowsNsis),
        ("windows", BundleType::Msi, UpdateTarget::WindowsMsi),
        ("linux", BundleType::AppImage, UpdateTarget::LinuxAppImage),
    ] {
        assert_eq!(
            UpdateTarget::for_installation(os, "x86_64", Some(bundle)).unwrap(),
            expected
        );
    }
    for (os, arch, bundle) in [
        ("windows", "aarch64", Some(BundleType::Nsis)),
        ("windows", "x86", Some(BundleType::Msi)),
        ("windows", "x86_64", None),
        ("linux", "aarch64", Some(BundleType::AppImage)),
        ("linux", "x86_64", Some(BundleType::Deb)),
        ("linux", "x86_64", Some(BundleType::Rpm)),
        ("linux", "x86_64", None),
        ("macos", "aarch64", Some(BundleType::App)),
        ("android", "riscv64", None),
    ] {
        assert!(UpdateTarget::for_installation(os, arch, bundle).is_err());
    }
}

#[test]
fn stable_and_beta_installations_select_their_own_file_from_a_mixed_release() {
    let files = [
        (UpdateTarget::Android, "eden-cheats-manager.apk"),
        (
            UpdateTarget::WindowsNsis,
            "Eden.Cheats.Manager_0.3.0_x64-setup.exe",
        ),
        (
            UpdateTarget::WindowsMsi,
            "Eden.Cheats.Manager_0.3.0_x64_en-US.msi",
        ),
        (
            UpdateTarget::LinuxAppImage,
            "Eden.Cheats.Manager_0.3.0_amd64.AppImage",
        ),
    ];
    let mut data = release("v0.3.0");
    data["assets"] = json!(files
        .iter()
        .map(|(_, name)| json!({
            "name": name, "state": "uploaded", "size": 12345,
            "browser_download_url": "https://untrusted.example/other.exe"
        }))
        .collect::<Vec<_>>());
    data["assets"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name":"SHA256SUMS","state":"uploaded","size":409}));
    let data = serde_json::to_vec(&data).unwrap();
    for current in ["0.2.3", "0.3.0-beta.4"] {
        let current = Version::parse(current).unwrap();
        for (target, name) in files {
            let update = select_release(&data, &current, target).unwrap().unwrap();
            let download = serde_json::to_value(update).unwrap()["download"].clone();
            assert_eq!(
                download,
                json!({"name": name, "size": 12345,
                "url": format!("{RELEASES_URL}/download/v0.3.0/{name}")})
            );
        }
    }
}

#[test]
fn missing_duplicate_and_unfinished_downloads_are_errors() {
    let valid = release("v0.3.0")["assets"][0].clone();
    for assets in [json!([]), json!([valid.clone(), valid.clone()])] {
        let mut data = release("v0.3.0");
        data["assets"] = assets;
        assert!(select(data, "0.2.1").is_err());
    }
    for (field, value) in [
        ("size", json!(0)),
        ("size", json!(-1)),
        ("state", json!("starter")),
        ("name", json!("other.apk")),
    ] {
        let mut data = release("v0.3.0");
        data["assets"][0][field] = value;
        assert!(select(data, "0.2.1").is_err());
    }
    let mut data = release("v0.3.0");
    data.as_object_mut().unwrap().remove("assets");
    assert!(fetch_response(200, &data.to_string()).is_err());
    assert!(select(data.clone(), "0.2.1").is_err());
    assert!(select(data, "0.3.0").unwrap().is_none());
}

#[test]
fn a_different_version_or_architecture_cannot_substitute_for_a_missing_installer() {
    for name in [
        "Eden.Cheats.Manager_0.2.1_x64-setup.exe",
        "Eden.Cheats.Manager_0.3.0_arm64-setup.exe",
        "Eden.Cheats.Manager_0.3.0_x64_en-US.msi",
    ] {
        let mut data = release("v0.3.0");
        data["assets"][0]["name"] = json!(name);
        assert!(select_release(
            &serde_json::to_vec(&data).unwrap(),
            &Version::new(0, 2, 1),
            UpdateTarget::WindowsNsis
        )
        .is_err());
    }
}

fn fetch_response(status: u16, body: &str) -> Result<Option<AvailableUpdate>, String> {
    fetch_pages(vec![(status, body.to_owned())], "0.2.1", false)
}

fn fetch_pages(
    pages: Vec<(u16, String)>,
    current: &str,
    include_beta: bool,
) -> Result<Option<AvailableUpdate>, String> {
    use std::{
        io::{Read, Write},
        net::{TcpListener, TcpStream},
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        for (index, (status, body)) in pages.into_iter().enumerate() {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut request = [0; 4096];
            let len = stream.read(&mut request).unwrap();
            let path = if include_beta {
                format!("/releases?per_page={RELEASES_PER_PAGE}&page={}", index + 1)
            } else {
                "/releases/latest".into()
            };
            assert!(request[..len].starts_with(format!("GET {path} ").as_bytes()));
            let response = format!(
                "HTTP/1.1 {status} Test\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(response.as_bytes());
        }
    });
    let client = Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(3))
        .build()
        .unwrap();
    let result = tauri::async_runtime::block_on(fetch_update(
        &client,
        &format!("http://{address}/releases"),
        &Version::parse(current).unwrap(),
        UpdateTarget::Android,
        include_beta,
    ));
    // Wake the fixture if the client returned before requesting an expected page.
    drop(TcpStream::connect(address));
    server.join().unwrap();
    result
}

fn prerelease(tag: &str) -> serde_json::Value {
    let mut record = release(tag);
    record["prerelease"] = json!(true);
    record
}

#[test]
fn beta_opt_in_and_android_return_use_distinct_apks_from_the_same_release() {
    for (stable, tag) in [("0.2.3", "v0.3.0-beta.1"), ("0.3.0", "v0.4.0-beta.1")] {
        let version = Version::parse(stable).unwrap();
        let mut beta = prerelease(tag);
        assert!(select(beta.clone(), stable).unwrap().is_none());
        let without_return: Release = serde_json::from_value(beta.clone()).unwrap();
        assert!(android_return_package(&without_return, &version).is_err());

        let name = format!("eden-cheats-manager-stable-{stable}.apk");
        beta["assets"].as_array_mut().unwrap().push(json!({
            "name": name, "size": 123, "state": "uploaded"
        }));
        let feed = json!([beta, release(&format!("v{stable}"))]).to_string();
        let update = fetch_pages(vec![(200, feed)], stable, true)
            .unwrap()
            .unwrap();
        assert_eq!(update.version, &tag[1..]);
        assert_eq!(update.download.name, "eden-cheats-manager.apk");

        let release = serde_json::from_value(beta).unwrap();
        let rollback = android_return_package(&release, &version).unwrap();
        assert_eq!(rollback.version, stable);
        assert_eq!(
            rollback.download.url,
            format!("{RELEASES_URL}/download/{tag}/{name}")
        );
    }
}

#[test]
fn beta_opt_in_selects_the_highest_eligible_version_across_pages() {
    let mut draft = prerelease("v0.4.0-beta.1");
    draft["draft"] = json!(true);
    let mut page = vec![
        draft,
        prerelease("v0.4.0-rc.1"),
        prerelease("v0.4.0"),
        release("v0.4.0-beta.1"),
        prerelease("v0.4.0-beta.0"),
        release("nightly"),
        release("v0.2.3"),
        prerelease("v0.3.0-beta.2"),
    ];
    page.resize(RELEASES_PER_PAGE, release("v0.2.1"));
    let next_page = json!([prerelease("v0.3.0-beta.10"), prerelease("v0.3.0-beta.1")]);
    let selected = fetch_pages(
        vec![(200, json!(page).to_string()), (200, next_page.to_string())],
        "0.2.3",
        true,
    )
    .unwrap()
    .unwrap();
    assert_eq!(selected.version, "0.3.0-beta.10");
    assert!(selected
        .download
        .url
        .ends_with("/v0.3.0-beta.10/eden-cheats-manager.apk"));
}

#[test]
fn beta_testers_get_the_final_stable_release_and_never_a_downgrade() {
    let releases = json!([prerelease("v0.3.0-beta.4"), release("v0.3.0")]).to_string();
    let check = |current| fetch_pages(vec![(200, releases.clone())], current, true).unwrap();
    for current in ["0.2.3", "0.3.0-beta.1", "0.3.0-beta.4"] {
        assert_eq!(check(current).unwrap().version, "0.3.0");
    }
    assert!(check("0.3.0").is_none());
    assert!(check("0.4.0-beta.1").is_none());
    assert!(select(prerelease("v0.3.0-beta.2"), "0.2.3")
        .unwrap()
        .is_none());
}

#[test]
fn successful_http_response_is_checked_for_a_newer_release() {
    let update = fetch_response(200, &release("v0.3.0").to_string())
        .unwrap()
        .unwrap();
    assert_eq!(update.version, "0.3.0");
    assert!(fetch_response(200, &release("v0.2.1").to_string())
        .unwrap()
        .is_none());
}

#[test]
fn failed_http_checks_are_not_reported_as_up_to_date() {
    for status in [403, 404, 429, 500] {
        assert!(fetch_response(status, "{}").is_err(), "HTTP {status}");
    }
    assert!(fetch_response(200, "<html>Service unavailable</html>").is_err());
}

#[test]
fn oversized_responses_are_rejected_before_parsing() {
    let result = fetch_response(200, &" ".repeat(MAX_RESPONSE_BYTES + 1));
    assert!(result.unwrap_err().contains("size limit"));
}
