use crate::cheat_identity::InstalledSection;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledCheat {
    pub cheat_name: String,
    pub build_id: String,
    pub sections: Vec<InstalledSection>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledFile {
    pub title_id: String,
    pub build_id: String,
    pub cheat_name: String,
    pub destination: String,
}

impl InstalledFile {
    pub(crate) fn contains_code(
        &self,
        base_title: &str,
        fingerprint: &str,
    ) -> Result<bool, String> {
        validate_cheat_target(&self.title_id, &self.cheat_name, &self.build_id)?;
        let filename = format!("{}.txt", self.build_id);
        let parts = [
            self.title_id.as_str(),
            &self.cheat_name,
            "cheats",
            &filename,
        ];
        #[cfg(target_os = "android")]
        let file =
            crate::android_native::open_installed_cheat(&parts.join("/"), &self.destination)?;
        #[cfg(not(target_os = "android"))]
        let file = {
            let path = checked_path(&self.destination, &parts)?;
            if !path.is_file() {
                return Ok(false);
            }
            std::fs::File::open(path).map_err(|e| e.to_string())?
        };
        Ok(installed_sections(file, base_title, &self.build_id)
            .iter()
            .any(|section| section.fingerprint == fingerprint))
    }
}

pub(crate) const MAX_CHEAT_BYTES: usize = 4 * 1024 * 1024;

pub(crate) fn installed_sections(
    file: std::fs::File,
    base_title: &str,
    build: &str,
) -> Vec<InstalledSection> {
    use std::io::Read;
    let mut content = String::new();
    if file
        .take(MAX_CHEAT_BYTES as u64 + 1)
        .read_to_string(&mut content)
        .is_err()
        || content.len() > MAX_CHEAT_BYTES
    {
        return Vec::new();
    }
    crate::cheat_identity::installed_sections(base_title, build, &content)
}

pub(crate) fn validate_hex_id(value: &str) -> Result<(), String> {
    if value.len() != 16 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("Title ID and Build ID must be 16 hexadecimal characters.".into());
    }
    Ok(())
}

pub(crate) fn validate_cheat_target(title: &str, name: &str, build: &str) -> Result<(), String> {
    validate_hex_id(title)?;
    validate_hex_id(build)?;
    if name.trim().is_empty() || matches!(name, "." | "..") || name.contains(['/', '\\', ':', '\0'])
    {
        return Err("Cheat name must be a single folder name.".into());
    }
    Ok(())
}

// The selected root may itself be a user-selected link. Children must not redirect
// file operations outside it. This is not a lock against concurrent local changes.
fn checked_path(root: &str, parts: &[&str]) -> Result<PathBuf, String> {
    if root.trim().is_empty() || !std::path::Path::new(root).is_dir() {
        return Err("Select an existing Eden load directory in Settings.".into());
    }
    let mut path = PathBuf::from(root);
    for part in parts {
        path.push(part);
        match std::fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                return Err("Cheat paths must not contain symbolic links.".into());
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.to_string()),
        }
    }
    Ok(path)
}

// ── PC ────────────────────────────────────────────────────────────────────────

#[tauri::command]
pub fn install_cheat_pc(
    load_dir: String,
    title_id: String,
    cheat_name: String,
    build_id: String,
    content: String,
) -> Result<(), String> {
    write_cheat_pc(&load_dir, &title_id, &cheat_name, &build_id, &content, true)
}

pub(crate) fn write_cheat_pc(
    load_dir: &str,
    title_id: &str,
    cheat_name: &str,
    build_id: &str,
    content: &str,
    replace: bool,
) -> Result<(), String> {
    use std::io::Write;
    validate_cheat_target(title_id, cheat_name, build_id)?;
    let file = checked_path(
        load_dir,
        &[title_id, cheat_name, "cheats", &format!("{build_id}.txt")],
    )?;
    log::info!("[cheats] install_pc title={title_id} build={build_id} name={cheat_name}");
    let cheats_dir = file.parent().unwrap();
    std::fs::create_dir_all(&cheats_dir).map_err(|e| e.to_string())?;
    let mut options = std::fs::OpenOptions::new();
    options.write(true);
    if replace {
        options.create(true).truncate(true);
    } else {
        options.create_new(true);
    }
    options
        .open(&file)
        .and_then(|mut f| f.write_all(content.as_bytes()))
        .map_err(|e| e.to_string())?;
    log::info!("[cheats] install_pc OK: {}", file.display());
    Ok(())
}

#[tauri::command]
pub fn list_installed_cheats_pc(
    load_dir: String,
    title_id: String,
    base_title_id: Option<String>,
) -> Result<Vec<InstalledCheat>, String> {
    validate_hex_id(&title_id)?;
    log::debug!("[cheats] list_installed_pc title={title_id} load_dir={load_dir}");
    let title_dir = checked_path(&load_dir, &[&title_id])?;
    if !title_dir.exists() {
        return Ok(Vec::new());
    }
    let mut result = Vec::new();
    for entry in std::fs::read_dir(&title_dir)
        .map_err(|e| e.to_string())?
        .flatten()
    {
        let cheat_name = entry.file_name().to_string_lossy().to_string();
        let cheats_dir = checked_path(&load_dir, &[&title_id, &cheat_name, "cheats"])?;
        if cheats_dir.is_dir() {
            for f in std::fs::read_dir(&cheats_dir)
                .map_err(|e| e.to_string())?
                .flatten()
            {
                let fname = f.file_name().to_string_lossy().to_string();
                if fname.ends_with(".txt") {
                    let build_id = fname.strip_suffix(".txt").unwrap().to_string();
                    if validate_cheat_target(&title_id, &cheat_name, &build_id).is_err() {
                        continue;
                    }
                    let path =
                        checked_path(&load_dir, &[&title_id, &cheat_name, "cheats", &fname])?;
                    let sections = base_title_id
                        .as_deref()
                        .filter(|_| path.is_file())
                        .and_then(|title| {
                            std::fs::File::open(&path)
                                .ok()
                                .map(|file| installed_sections(file, title, &build_id))
                        })
                        .unwrap_or_default();
                    log::debug!("[cheats] found pc installed: {cheat_name}/{build_id}");
                    result.push(InstalledCheat {
                        cheat_name: cheat_name.clone(),
                        build_id,
                        sections,
                    });
                }
            }
        }
    }
    log::info!("[cheats] list_installed_pc -> {} entries", result.len());
    Ok(result)
}

#[tauri::command]
pub fn delete_cheat_pc(
    load_dir: String,
    title_id: String,
    cheat_name: String,
    build_id: String,
) -> Result<(), String> {
    validate_cheat_target(&title_id, &cheat_name, &build_id)?;
    log::info!("[cheats] delete_pc title={title_id} build={build_id} name={cheat_name}");
    let file = checked_path(
        &load_dir,
        &[&title_id, &cheat_name, "cheats", &format!("{build_id}.txt")],
    )?;
    match std::fs::remove_file(&file) {
        Ok(()) => {
            log::info!("[cheats] delete_pc OK: {}", file.display());
            let cheats_dir = file.parent().unwrap();
            let _ = std::fs::remove_dir(cheats_dir);
            let _ = std::fs::remove_dir(cheats_dir.parent().unwrap());
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.to_string()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    const TITLE: &str = "01007300020FA000";
    const BUILD: &str = "4b159f0f7a360669";

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "ecm-cheat-test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }
        fn root(&self) -> String {
            self.0.to_string_lossy().into_owned()
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn rejects_unsafe_components_before_file_operations() {
        let fixture = Fixture::new();
        for name in [
            "",
            " ",
            ".",
            "..",
            "../escape",
            "/absolute",
            "C:\\escape",
            "foo/bar",
            "bad\0name",
        ] {
            assert!(install_cheat_pc(
                fixture.root(),
                TITLE.into(),
                name.into(),
                BUILD.into(),
                "test".into()
            )
            .is_err());
            assert!(
                delete_cheat_pc(fixture.root(), TITLE.into(), name.into(), BUILD.into()).is_err()
            );
        }
        for id in [
            "",
            "../escape",
            "/absolute",
            "01007300020FA00Z",
            "01007300020FA0000",
        ] {
            assert!(validate_cheat_target(id, "Valid", BUILD).is_err());
            assert!(validate_cheat_target(TITLE, "Valid", id).is_err());
            assert!(list_installed_cheats_pc(fixture.root(), id.into(), None).is_err());
        }
        assert_eq!(std::fs::read_dir(&fixture.0).unwrap().count(), 0);
    }

    #[test]
    fn installed_votes_follow_the_sections_on_disk_and_the_base_title() {
        let fixture = Fixture::new();
        let folder_title = "01007300020FA800";
        let write = |content| {
            write_cheat_pc(&fixture.root(), folder_title, "Pack", BUILD, content, true).unwrap()
        };
        let read = || {
            list_installed_cheats_pc(fixture.root(), folder_title.into(), Some(TITLE.into()))
                .unwrap()
                .remove(0)
        };
        write("\u{feff}{Master}\nAAAAAAAA\n[Money]\n00000001\n[Credit]\n[Health]\n00000002");
        let file = read();
        assert_eq!(file.sections.len(), 2);
        assert_eq!(file.sections[0].name, "Money");
        assert_eq!(
            file.sections[1].fingerprint,
            crate::cheat_identity::fingerprint(TITLE, BUILD, Some("AAAAAAAA"), "00000002")
        );
        write("[Money]\n00000003");
        let updated = read();
        assert_eq!(updated.sections.len(), 1);
        assert_ne!(
            file.sections[0].fingerprint,
            updated.sections[0].fingerprint
        );
        write("[Credit only]");
        assert!(read().sections.is_empty());
    }

    #[test]
    fn install_list_replace_delete_preserves_filename_case_and_other_files() {
        let fixture = Fixture::new();
        let name = "Max Money (Custom)";
        let write = |content: &str| {
            install_cheat_pc(
                fixture.root(),
                TITLE.into(),
                name.into(),
                BUILD.into(),
                content.into(),
            )
        };
        write("first").unwrap();
        write("replacement").unwrap();
        let dir = fixture.0.join(TITLE).join(name).join("cheats");
        std::fs::write(dir.join("notes.txt"), "keep").unwrap();
        let files = list_installed_cheats_pc(fixture.root(), TITLE.into(), None).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].build_id, BUILD);
        assert_eq!(
            std::fs::read_to_string(dir.join(format!("{BUILD}.txt"))).unwrap(),
            "replacement"
        );
        delete_cheat_pc(
            fixture.root(),
            TITLE.into(),
            files[0].cheat_name.clone(),
            files[0].build_id.clone(),
        )
        .unwrap();
        assert!(!dir.join(format!("{BUILD}.txt")).exists());
        assert_eq!(
            std::fs::read_to_string(dir.join("notes.txt")).unwrap(),
            "keep"
        );
    }

    #[cfg(unix)]
    #[test]
    fn refuses_symlinked_children_without_touching_destination() {
        let fixture = Fixture::new();
        let outside = Fixture::new();
        std::os::unix::fs::symlink(&outside.0, fixture.0.join(TITLE)).unwrap();
        assert!(install_cheat_pc(
            fixture.root(),
            TITLE.into(),
            "Name".into(),
            BUILD.into(),
            "test".into()
        )
        .is_err());
        assert!(list_installed_cheats_pc(fixture.root(), TITLE.into(), None).is_err());
        assert!(
            delete_cheat_pc(fixture.root(), TITLE.into(), "Name".into(), BUILD.into()).is_err()
        );
        assert_eq!(std::fs::read_dir(&outside.0).unwrap().count(), 0);
    }
}
