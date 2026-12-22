use crate::updates::is_beta;
use reqwest::Url;
use semver::Version;
use std::ffi::OsStr;
use tauri::AppHandle;

pub enum Endpoint {
    Community,
    Feedback,
}

impl Endpoint {
    pub fn url(&self, app: &AppHandle) -> Option<Url> {
        let configured = match self {
            Self::Community => std::env::var_os("EDC_COMMUNITY_URL")
                .or_else(|| option_env!("EDC_COMMUNITY_URL").map(Into::into)),
            Self::Feedback => std::env::var_os("EDC_FEEDBACK_URL"),
        };
        self.resolve(&app.package_info().version, configured.as_deref())
    }

    fn resolve(&self, version: &Version, configured: Option<&OsStr>) -> Option<Url> {
        let address = match configured {
            Some(value) => value.to_str()?.trim(),
            None if !version.pre.is_empty() && !is_beta(version) => return None,
            // The community URL also identifies the local database holding beta players' voting keys.
            None => match self {
                Self::Community => "https://edc-community-beta.saluix.workers.dev/",
                Self::Feedback => "https://edc-feedback-beta.saluix.workers.dev/v1/feedback",
            },
        };
        let url = Url::parse(address).ok()?;
        let host = url.host_str()?;
        if !url.username().is_empty() || url.password().is_some() {
            return None;
        }
        let valid = match self {
            Self::Community => {
                let local = matches!(host, "localhost" | "127.0.0.1" | "[::1]" | "10.0.2.2");
                (url.scheme() == "https" || (url.scheme() == "http" && local))
                    && url.query().is_none()
                    && url.fragment().is_none()
                    && url.path() == "/"
            }
            Self::Feedback => matches!(url.scheme(), "http" | "https"),
        };
        valid.then_some(url)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_and_beta_keep_the_existing_services() {
        for version in ["0.3.0-beta.4", "0.3.0"] {
            let version = Version::parse(version).unwrap();
            assert_eq!(
                Endpoint::Community
                    .resolve(&version, None)
                    .unwrap()
                    .as_str(),
                "https://edc-community-beta.saluix.workers.dev/"
            );
            assert_eq!(
                Endpoint::Feedback.resolve(&version, None).unwrap().as_str(),
                "https://edc-feedback-beta.saluix.workers.dev/v1/feedback"
            );
        }
        let rc = Version::parse("0.3.0-rc.1").unwrap();
        assert!(Endpoint::Community.resolve(&rc, None).is_none());
        assert!(Endpoint::Feedback.resolve(&rc, None).is_none());
    }

    #[test]
    fn explicit_configuration_takes_precedence_even_when_invalid() {
        for (endpoint, local) in [
            (Endpoint::Community, "http://127.0.0.1:8787/"),
            (Endpoint::Feedback, "http://127.0.0.1:8787/v1/feedback"),
        ] {
            for version in ["0.3.0-beta.4", "0.3.0", "0.3.0-rc.1"] {
                let version = Version::parse(version).unwrap();
                let resolve = |address: &str| endpoint.resolve(&version, Some(OsStr::new(address)));
                assert_eq!(resolve(local).unwrap().as_str(), local);
                for invalid in [
                    "",
                    "invalid",
                    "file:///tmp/feedback",
                    "https://user@example.com/",
                ] {
                    assert!(resolve(invalid).is_none());
                }
            }
        }
    }

    #[test]
    fn community_requires_a_root_url_and_https_outside_local_testing() {
        for invalid in [
            "http://example.org/",
            "https://example.org/path",
            "https://example.org/?query",
            "https://example.org/#fragment",
        ] {
            assert!(Endpoint::Community
                .resolve(&Version::new(0, 3, 0), Some(OsStr::new(invalid)))
                .is_none());
        }
    }
}
