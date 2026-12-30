use serde::Serialize;
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Serialize, serde::Deserialize)]
pub struct Section {
    pub name: String,
    pub content: String,
    pub fingerprint: Option<String>,
}

pub fn fingerprint(title: &str, build: &str, master: Option<&str>, code: &str) -> String {
    // Same tuple that the community Worker hashes when it accepts a shared code.
    let bytes = serde_json::to_vec(&(
        title.to_ascii_uppercase(),
        build.to_ascii_uppercase(),
        master,
        code,
    ))
    .expect("strings serialize to JSON");
    hex::encode(Sha256::digest(bytes))
}

fn instructions(lines: &[&str]) -> String {
    let mut result = Vec::new();
    for line in lines {
        let line = line
            .split("//")
            .next()
            .unwrap_or("")
            .split(['#', ';'])
            .next()
            .unwrap_or("");
        let words: Vec<_> = line.split_ascii_whitespace().collect();
        if !words.is_empty()
            && words
                .iter()
                .all(|w| w.len() == 8 && w.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            result.push(words.join(" ").to_ascii_uppercase());
        }
    }
    result.join("\n")
}

pub(crate) fn master_prefix(master: Option<&str>) -> String {
    master
        .map(|code| format!("{{Master Code}}\n{code}\n\n"))
        .unwrap_or_default()
}

pub fn provided_sections(title: &str, build: &str, content: &str) -> Vec<Section> {
    map_sections(content, |name, lines, master, code| {
        let id = (!code.is_empty()).then(|| fingerprint(title, build, master, code));
        let content = lines.join("\n").trim_end().to_owned();
        let content = match (master, &id) {
            (Some(master), Some(_)) => master_prefix(Some(master)) + &content,
            _ => content,
        };
        Some(Section {
            name: name.to_owned(),
            content,
            fingerprint: id,
        })
    })
}

#[derive(Debug, Clone, Serialize, serde::Deserialize)]
pub struct InstalledSection {
    pub name: String,
    pub fingerprint: String,
}

pub fn installed_sections(title: &str, build: &str, content: &str) -> Vec<InstalledSection> {
    map_sections(content, |name, _, master, code| {
        (!code.is_empty()).then(|| InstalledSection {
            name: name.to_owned(),
            fingerprint: fingerprint(title, build, master, code),
        })
    })
}

// A custom entry installs one bracketed section at a time. Fingerprint the
// exact text that the custom installer writes, including any trailing master.
pub fn custom_sections(title: &str, build: &str, content: &str) -> Vec<Section> {
    // Imported standalone files carry their shared master before the named code.
    // Older manual entries may instead attach a trailing master to just one code.
    if content
        .trim_start_matches('\u{feff}')
        .trim_start()
        .starts_with('{')
    {
        return provided_sections(title, build, content);
    }
    let mut sections = Vec::new();
    for line in content.split_inclusive('\n') {
        let header = line.trim().trim_start_matches('\u{feff}').trim_start();
        if let Some(name) = header.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
            if !name.is_empty() {
                sections.push(Section {
                    name: name.into(),
                    content: String::new(),
                    fingerprint: None,
                });
            }
        }
        if let Some(section) = sections.last_mut() {
            section.content.push_str(line);
        }
    }
    for section in &mut sections {
        section.content.truncate(section.content.trim_end().len());
        section.fingerprint = installed_sections(title, build, &section.content)
            .into_iter()
            .next()
            .map(|s| s.fingerprint);
    }
    sections
}

pub(crate) fn map_sections<T>(
    content: &str,
    mut section: impl FnMut(&str, &[&str], Option<&str>, &str) -> Option<T>,
) -> Vec<T> {
    let mut blocks: Vec<(bool, Vec<&str>)> = Vec::new();
    for line in content.trim_start_matches('\u{feff}').lines() {
        let header = line.trim();
        let master = header.starts_with('{') && header.ends_with('}');
        if header.len() > 2 && (master || header.starts_with('[') && header.ends_with(']')) {
            blocks.push((master, vec![line]));
        } else if let Some((_, lines)) = blocks.last_mut() {
            lines.push(line);
        }
    }
    let master = blocks
        .iter()
        .filter(|(master, _)| *master)
        .map(|(_, lines)| instructions(&lines[1..]))
        .filter(|code| !code.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let master = (!master.is_empty()).then_some(master.as_str());
    blocks
        .into_iter()
        .filter(|(master, lines)| !master && lines[1..].iter().any(|line| !line.trim().is_empty()))
        .filter_map(|(_, lines)| {
            let header = lines[0].trim();
            let code = instructions(&lines[1..]);
            section(&header[1..header.len() - 1], &lines, master, &code)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn custom_ratings_follow_the_installed_section_even_if_renamed() {
        let body = "04000000 00000004 00000002";
        let catalog = custom_sections(
            "AA",
            "BB",
            &format!("[Saved]\r\n{body}\r\n[Second]\r\n{body}\r\n{{Setup}}\r\n20000000"),
        );
        let installed = installed_sections("AA", "BB", &format!("[Renamed]\r\n{body}"));
        assert_eq!(catalog[0].content, format!("[Saved]\r\n{body}"));
        assert_eq!(
            catalog[0].fingerprint.as_deref(),
            Some(installed[0].fingerprint.as_str())
        );
        assert_eq!(
            catalog[1].fingerprint,
            Some(fingerprint("AA", "BB", Some("20000000"), body))
        );
    }

    #[test]
    fn named_sections_share_the_community_identity_only_with_the_same_build_and_master() {
        let sections = provided_sections("aa", "bb", "[Credits]\n{Required}\n04000000 aa000000 00000001\n[Money]\n04000000   00000000 0000000a // comment\n[Renamed]\n04000000 00000000 0000000A");
        assert_eq!(sections.len(), 2);
        assert_eq!(sections[0].name, "Money");
        let master = Some("04000000 AA000000 00000001");
        let body = "04000000 00000000 0000000A";
        assert_eq!(
            sections[0].fingerprint,
            Some(fingerprint("AA", "BB", master, body))
        );
        assert_eq!(sections[0].fingerprint, sections[1].fingerprint);
        assert!(sections[0]
            .content
            .starts_with("{Master Code}\n04000000 AA000000 00000001\n\n[Money]"));
        assert_ne!(
            sections[1].fingerprint,
            Some(fingerprint("AA", "CC", master, body))
        );
        assert_ne!(
            sections[1].fingerprint,
            Some(fingerprint("AA", "BB", None, body))
        );
    }
}
