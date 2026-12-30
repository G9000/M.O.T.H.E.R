//! Find and download this project's published Windows builds. Every request follows a tray click.
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{self, Error, Read, Write},
    path::Path,
    time::Duration,
};

const API: &str = "https://api.github.com/repos/G9000/M.O.T.H.E.R";
const DOWNLOADS: &str = "https://github.com/G9000/M.O.T.H.E.R/releases/download";
const API_LIMIT: u64 = 4 * 1024 * 1024;
const FILE_LIMIT: u64 = 512 * 1024 * 1024;
const REDIRECTS: usize = 4;

#[derive(Debug, PartialEq, Eq)]
struct Asset {
    name: &'static str,
    size: u64,
    sha256: [u8; 32],
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Release {
    pub(super) tag: String,
    pub(super) revision: String,
    assets: Vec<Asset>,
}

/// How the published revision relates to the installed one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Relation {
    Same,
    Newer(u64),
    Older,
    /// The installed revision is unpublished, on another branch or not recorded.
    Unknown,
}

fn is_revision(text: &str) -> bool {
    text.len() == 40 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn trusted_host(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    matches!(host, "github.com" | "api.github.com")
        || host
            .strip_suffix(".githubusercontent.com")
            .is_some_and(|sub| {
                !sub.is_empty() && sub.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
}

/// Follow redirects only within GitHub. Returns None for a missing page.
fn get(start: &str, seconds: u64) -> io::Result<Option<impl Read + use<>>> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .max_redirects(0)
        .http_status_as_error(false)
        .https_only(true)
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_global(Some(Duration::from_secs(seconds)))
        .user_agent("mother-tray")
        .build()
        .into();
    let mut url = start.to_owned();
    for _ in 0..=REDIRECTS {
        if !trusted_host(&url) {
            return Err(Error::other("GitHub sent an unexpected download address."));
        }
        let response = agent
            .get(&url)
            .call()
            .map_err(|_| Error::other("GitHub could not be reached. Check your connection."))?;
        match response.status().as_u16() {
            200 => return Ok(Some(response.into_body().into_reader())),
            404 => return Ok(None),
            301 | 302 | 303 | 307 | 308 => {
                url = response
                    .headers()
                    .get("location")
                    .and_then(|v| v.to_str().ok())
                    .ok_or_else(|| Error::other("GitHub sent an incomplete redirect."))?
                    .to_owned();
            }
            403 | 429 => {
                return Err(Error::other(
                    "GitHub is limiting requests from this network. Try again in an hour.",
                ));
            }
            status => return Err(Error::other(format!("GitHub returned HTTP {status}."))),
        }
    }
    Err(Error::other("GitHub redirected the download too often."))
}

fn json(path: &str) -> io::Result<Option<serde_json::Value>> {
    let Some(body) = get(&format!("{API}/{path}"), 30)? else {
        return Ok(None);
    };
    let mut bytes = Vec::new();
    body.take(API_LIMIT).read_to_end(&mut bytes)?;
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|_| Error::other("GitHub sent an unreadable reply."))
}

fn parse(reply: &serde_json::Value, names: &[&'static str]) -> io::Result<Release> {
    let invalid = || Error::other("The latest GitHub release has no complete Windows build.");
    let text = |value: &serde_json::Value| value.as_str().map(str::to_owned).ok_or_else(invalid);
    let tag = text(&reply["tag_name"])?;
    let revision = text(&reply["target_commitish"])?;
    let plain = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_');
    if reply["draft"] != false
        || reply["prerelease"] != false
        || tag.is_empty()
        || !tag.bytes().all(plain)
        || !is_revision(&revision)
    {
        return Err(invalid());
    }
    let published = reply["assets"].as_array().ok_or_else(invalid)?;
    let mut assets = Vec::new();
    for &name in names {
        let asset = published
            .iter()
            .find(|a| a["name"] == name && a["state"] == "uploaded")
            .ok_or_else(invalid)?;
        let size = asset["size"].as_u64().ok_or_else(invalid)?;
        let mut sha256 = [0; 32];
        let digest = asset["digest"]
            .as_str()
            .and_then(|d| d.strip_prefix("sha256:"))
            .ok_or_else(invalid)?;
        hex::decode_to_slice(digest, &mut sha256).map_err(|_| invalid())?;
        if size == 0 || size > FILE_LIMIT {
            return Err(invalid());
        }
        assets.push(Asset { name, size, sha256 });
    }
    Ok(Release {
        tag,
        revision,
        assets,
    })
}

fn relation(reply: Option<&serde_json::Value>) -> Relation {
    let Some(reply) = reply else {
        return Relation::Unknown;
    };
    match (reply["status"].as_str(), reply["ahead_by"].as_u64()) {
        (Some("identical"), _) => Relation::Same,
        (Some("ahead"), Some(commits)) => Relation::Newer(commits),
        (Some("behind"), _) => Relation::Older,
        _ => Relation::Unknown,
    }
}

/// Read the latest published build and compare it with the installed revision.
pub(super) fn latest(
    installed: Option<&str>,
    names: &[&'static str],
) -> io::Result<(Release, Relation)> {
    let reply = json("releases/latest")?
        .ok_or_else(|| Error::other("No Windows build has been published on GitHub yet."))?;
    let release = parse(&reply, names)?;
    let relation = match installed.filter(|r| is_revision(r)) {
        None => Relation::Unknown,
        Some(r) if r == release.revision => Relation::Same,
        // The second page omits the file list, which can be large.
        Some(r) => relation(
            json(&format!(
                "compare/{r}...{}?per_page=1&page=2",
                release.revision
            ))?
            .as_ref(),
        ),
    };
    Ok((release, relation))
}

fn save(body: impl Read, file: &Path, asset: &Asset) -> io::Result<()> {
    let mut body = body.take(asset.size + 1);
    let mut output = File::create_new(file)?;
    let mut digest = Sha256::new();
    let mut buffer = vec![0; 64 * 1024];
    let mut size = 0;
    loop {
        let count = body
            .read(&mut buffer)
            .map_err(|_| Error::other("The download was interrupted. Nothing was changed."))?;
        if count == 0 {
            break;
        }
        output.write_all(&buffer[..count])?;
        digest.update(&buffer[..count]);
        size += count as u64;
    }
    output.sync_all()?;
    if size != asset.size || digest.finalize()[..] != asset.sha256 {
        return Err(Error::other(format!(
            "The downloaded {} does not match GitHub's record. Nothing was changed.",
            asset.name
        )));
    }
    Ok(())
}

/// Download every component to an empty private folder and check each published SHA-256.
pub(super) fn download(release: &Release, folder: &Path) -> io::Result<()> {
    for asset in &release.assets {
        let url = format!("{DOWNLOADS}/{}/{}", release.tag, asset.name);
        let body = get(&url, 15 * 60)?
            .ok_or_else(|| Error::other("This GitHub release is no longer available."))?;
        save(body, &folder.join(asset.name), asset)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const NAMES: &[&str] = &["mother.exe", "mother-tray.exe"];

    fn published() -> serde_json::Value {
        let asset = |name: &str| {
            json!({"name": name, "state": "uploaded", "size": 5,
                "digest": format!("sha256:{}", hex::encode(Sha256::digest(b"build")))})
        };
        json!({"tag_name": "windows-7", "target_commitish": "a".repeat(40), "draft": false,
            "prerelease": false, "assets": [asset("mother.exe"), asset("mother-tray.exe")]})
    }

    #[test]
    fn only_a_complete_published_build_is_offered() {
        let release = parse(&published(), NAMES).unwrap();
        assert_eq!(release.tag, "windows-7");
        assert_eq!(release.assets.len(), 2);
        for (pointer, value) in [
            ("/tag_name", json!("../other")),
            ("/tag_name", json!("")),
            ("/target_commitish", json!("main")),
            ("/draft", json!(true)),
            ("/prerelease", json!(true)),
            ("/assets", json!([])),
            ("/assets/1/name", json!("other.exe")),
            ("/assets/1/state", json!("starter")),
            ("/assets/1/size", json!(0)),
            ("/assets/1/size", json!(FILE_LIMIT + 1)),
            ("/assets/1/digest", json!(null)),
            ("/assets/1/digest", json!("sha256:abcd")),
        ] {
            let mut reply = published();
            *reply.pointer_mut(pointer).unwrap() = value.clone();
            assert!(parse(&reply, NAMES).is_err(), "{pointer} {value}");
        }
    }

    #[test]
    fn an_update_is_newer_only_when_github_places_it_ahead() {
        for (reply, expected) in [
            (json!({"status":"ahead","ahead_by":3}), Relation::Newer(3)),
            (json!({"status":"identical","ahead_by":0}), Relation::Same),
            (json!({"status":"behind","ahead_by":0}), Relation::Older),
            (json!({"status":"diverged","ahead_by":2}), Relation::Unknown),
            (json!({}), Relation::Unknown),
        ] {
            assert_eq!(relation(Some(&reply)), expected);
        }
        assert_eq!(relation(None), Relation::Unknown);
    }

    #[test]
    fn redirects_stay_on_github_over_https() {
        for url in [
            "https://github.com/a",
            "https://api.github.com/a",
            "https://release-assets.githubusercontent.com/a?b",
        ] {
            assert!(trusted_host(url), "{url}");
        }
        for url in [
            "http://github.com/a",
            "https://github.com.example.com/a",
            "https://github.com@example.com/a",
            "https://example.com/.githubusercontent.com",
            "https://example.com\\.githubusercontent.com/a",
            "https://githubusercontent.com.example/a",
            "/relative",
        ] {
            assert!(!trusted_host(url), "{url}");
        }
    }

    #[test]
    fn altered_truncated_and_oversized_downloads_are_rejected() {
        let folder = tempfile::tempdir().unwrap();
        let release = parse(&published(), NAMES).unwrap();
        let try_save =
            |name: &str, body: &[u8]| save(body, &folder.path().join(name), &release.assets[0]);
        assert!(try_save("good", b"build").is_ok());
        for (name, body) in [("altered", "BUILD"), ("short", "buil"), ("long", "build!")] {
            assert!(try_save(name, body.as_bytes()).is_err(), "{name}");
        }
        assert!(try_save("good", b"build").is_err(), "never overwrite");
    }

    #[test]
    #[ignore = "reads the live GitHub release"]
    fn the_published_release_downloads_and_verifies() {
        let folder = tempfile::tempdir().unwrap();
        let names = super::super::update::components(super::super::Launcher::Standalone);
        let (release, _) = latest(None, names).unwrap();
        assert_eq!(
            latest(Some(&release.revision), names).unwrap().1,
            Relation::Same
        );
        let parent = "e54c969b1764a178c88055a9933ce3c55e3e8915";
        assert!(matches!(
            latest(Some(parent), names).unwrap().1,
            Relation::Newer(_)
        ));
        assert_eq!(
            latest(Some(&"0".repeat(40)), names).unwrap().1,
            Relation::Unknown
        );
        download(&release, folder.path()).unwrap();
        assert_eq!(folder.path().read_dir().unwrap().count(), names.len());
    }
}
