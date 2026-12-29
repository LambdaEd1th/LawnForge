use super::*;

pub(super) async fn check_latest() -> Result<Update, String> {
    let mut request = HttpRequest::get(API).header("Accept", "application/vnd.github+json");
    request.follow_redirects = false;
    #[cfg(not(target_arch = "wasm32"))]
    let request = request.header("User-Agent", crate::APP_NAME);
    let mut response = pin!(fetch(request));
    let mut deadline = pin!(timer(Duration::from_secs(10)));
    let response = poll_fn(|cx| {
        if let Poll::Ready(response) = response.as_mut().poll(cx) {
            Poll::Ready(response)
        } else if deadline.as_mut().poll(cx).is_ready() {
            Poll::Ready(Err("The update request timed out".into()))
        } else {
            Poll::Pending
        }
    })
    .await?;
    release_status(response.status(), &response.body, VERSION)
}

fn release_status(code: u16, body: &[u8], current: &str) -> Result<Update, String> {
    if !(200..300).contains(&code) {
        return Err(format!("GitHub returned HTTP {code}"));
    }
    #[derive(serde::Deserialize)]
    struct Release {
        tag_name: String,
    }
    let release: Release = serde_json::from_slice(body)
        .map_err(|error| format!("Invalid release response: {error}"))?;
    let latest = semver::Version::parse(release.tag_name.trim().trim_start_matches(['v', 'V']))
        .map_err(|error| format!("Invalid latest release version: {error}"))?;
    let current = semver::Version::parse(current).map_err(|error| error.to_string())?;
    Ok(if latest > current {
        Update::Available(latest.to_string())
    } else {
        Update::Current
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packaged_identity_and_update_permission_match_the_rust_app() {
        let manifest: serde_json::Value =
            serde_json::from_str(include_str!("../../nsh.json")).unwrap();
        assert_eq!(manifest["name"], crate::APP_NAME);
        assert_eq!(manifest["id"], crate::APP_ID);
        assert_eq!(env!("CARGO_PKG_NAME"), crate::APP_NAME.to_ascii_lowercase());
        let repo = crate::REPOSITORY
            .strip_prefix("https://github.com/")
            .unwrap();
        let path = format!("/repos/{repo}/releases/latest");
        assert_eq!(API, format!("https://api.github.com{path}"));
        let rules = manifest["capabilities"]["network"]["http"]
            .as_array()
            .unwrap();
        assert!(rules.iter().any(|rule| {
            rule["host"] == "api.github.com"
                && rule["methods"] == serde_json::json!(["GET"])
                && rule["paths"] == serde_json::json!([path])
        }));
    }

    #[test]
    fn update_compares_release_versions_and_rejects_invalid_responses() {
        assert!(
            matches!(release_status(200, br#"{"tag_name":"v1.0.10"}"#, "1.0.9"), Ok(Update::Available(v)) if v=="1.0.10")
        );
        assert!(matches!(
            release_status(200, br#"{"tag_name":"v1.0.0"}"#, "1.0.1"),
            Ok(Update::Current)
        ));
        assert!(release_status(503, b"", VERSION).is_err());
        assert!(release_status(200, br#"{"tag_name":"banana"}"#, VERSION).is_err());
        assert!(release_status(200, b"{}", VERSION).is_err());
    }
}
