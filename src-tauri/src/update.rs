use crate::{Result, Shared};
use reqwest::Client;
use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::time::Duration;
use tauri::{AppHandle, Manager, WebviewWindow};
use tauri_plugin_updater::UpdaterExt;

const LATEST: &str = "https://api.github.com/repos/mjone2025/VoiceType/releases/latest";
const DOWNLOAD: &str = "https://github.com/mjone2025/VoiceType/releases/download";
const NETWORK: &str = "GitHub에 연결할 수 없습니다. 잠시 후 다시 확인하세요.";
const INVALID: &str = "공식 릴리스 정보를 확인할 수 없습니다.";
const CHANGED: &str = "최신 버전이 바뀌었습니다. 다시 확인하세요.";
const UNVERIFIED: &str = "설치 파일의 서명이나 버전이 일치하지 않아 업데이트를 중단했습니다.";
const MAX_INSTALLER: usize = 96 * 1024 * 1024;

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    immutable: bool,
    body: Option<String>,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    state: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    version: String,
    notes: Vec<String>,
    newer: bool,
    can_install: bool,
}

fn installer_name(version: &str) -> String {
    format!("VoiceType_{version}_x64-setup.exe")
}

// Only expose the change list, never arbitrary HTML, commands or links from release notes.
fn changes(body: &str) -> Vec<String> {
    body.lines()
        .skip_while(|line| line.trim() != "## 변경 사항")
        .skip(1)
        .take_while(|line| !line.trim_start().starts_with('#'))
        .filter_map(|line| line.trim().strip_prefix("- "))
        .take(8)
        .map(|line| line.chars().take(300).collect())
        .collect()
}

impl Release {
    fn preview(&self, current: &Version, has_key: bool) -> Result<Preview> {
        let version = self.tag_name.strip_prefix('v').ok_or(INVALID)?;
        let latest = Version::parse(version).map_err(|_| INVALID)?;
        if self.draft || self.prerelease || !latest.pre.is_empty() || !latest.build.is_empty() {
            return Err(INVALID);
        }
        let name = installer_name(version);
        let uploaded = |file: &str| {
            self.assets
                .iter()
                .any(|a| a.name == file && a.state == "uploaded")
        };
        let newer = latest.cmp_precedence(current).is_gt();
        Ok(Preview {
            version: version.to_string(),
            notes: changes(self.body.as_deref().unwrap_or_default()),
            newer,
            can_install: newer
                && has_key
                && self.immutable
                && uploaded(&name)
                && uploaded(&format!("{name}.sig")),
        })
    }
}

fn client() -> Result<Client> {
    Client::builder()
        .user_agent("VoiceType-Windows-Updater")
        .https_only(true)
        .connect_timeout(Duration::from_secs(8))
        .build()
        .map_err(|_| NETWORK)
}

async fn fetch(client: &Client, url: &str, limit: usize, seconds: u64) -> Result<Vec<u8>> {
    let mut response = client
        .get(url)
        .timeout(Duration::from_secs(seconds))
        .send()
        .await
        .map_err(|_| NETWORK)?;
    if !response.status().is_success() {
        return Err(NETWORK);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| NETWORK)? {
        if chunk.len() > limit - bytes.len() {
            return Err(INVALID);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

async fn latest(app: &AppHandle, client: &Client) -> Result<Preview> {
    let data = fetch(client, LATEST, 1024 * 1024, 15).await?;
    let release: Release = serde_json::from_slice(&data).map_err(|_| INVALID)?;
    let has_key = app
        .config()
        .plugins
        .0
        .get("updater")
        .and_then(|cfg| cfg["pubkey"].as_str())
        .is_some_and(|key| !key.trim().is_empty());
    release.preview(&app.package_info().version, has_key)
}

#[tauri::command]
pub async fn check_update(window: WebviewWindow) -> Result<Preview> {
    if window.label() != "main" {
        return Err(INVALID);
    }
    latest(window.app_handle(), &client()?).await
}

// The same lock arbitrates starting a dictation, saving settings and updating.
// Never hold it across a network request. A failed or cancelled request releases the gate.
struct Installing<'a>(&'a Shared);
impl<'a> Installing<'a> {
    fn start(shared: &'a Shared) -> Result<Self> {
        let mut state = shared.lock().unwrap();
        if state.active.is_some() || state.capturing {
            return Err("받아쓰기나 단축키 지정을 마친 뒤 다시 시도하세요.");
        }
        if state.updating {
            return Err("이미 업데이트 중입니다.");
        }
        state.updating = true;
        Ok(Self(shared))
    }
}
impl Drop for Installing<'_> {
    fn drop(&mut self) {
        self.0.lock().unwrap().updating = false;
    }
}

#[tauri::command]
pub async fn install_update(window: WebviewWindow, version: String) -> Result<()> {
    if window.label() != "main" {
        return Err(INVALID);
    }
    let app = window.app_handle();
    let state = app.state::<Shared>();
    let _guard = Installing::start(&state)?;
    let client = client()?;
    let offer = latest(app, &client).await?;
    if !offer.can_install || offer.version != version {
        return Err(CHANGED);
    }

    // Neither the webview nor the release metadata can supply an executable URL.
    let url = format!("{DOWNLOAD}/v{version}/{}", installer_name(&version));
    let sig = fetch(&client, &format!("{url}.sig"), 8192, 15).await?;
    let signature = std::str::from_utf8(&sig).map_err(|_| UNVERIFIED)?.trim();
    let updater = app
        .updater_builder()
        .endpoints(vec![LATEST.parse().map_err(|_| INVALID)?])
        .map_err(|_| INVALID)?
        .restart_after_install(true)
        .build()
        .map_err(|_| INVALID)?;
    // restore_update enforces signed version binding. install rechecks the
    // signature before handing the verified NSIS file to the Windows installer.
    let update = updater.restore_update(json!({
        "version": version, "platforms": {"windows-x86_64": {"url": url, "signature": signature}}
    })).map_err(|_| INVALID)?.ok_or(CHANGED)?;
    let bytes = fetch(&client, &url, MAX_INSTALLER, 120).await?;
    update.verify(&bytes).map_err(|_| UNVERIFIED)?;
    // A started installer ends this process without the usual exit event.
    crate::platform::allow_shift_hotkeys(true);
    update
        .install(&bytes)
        .map_err(|_| "설치 프로그램을 시작할 수 없습니다. VoiceType을 다시 열어 시도하세요.")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str) -> Release {
        let name = installer_name("0.2.15");
        let body =
            "# VoiceType\r\n## 변경 사항\r\n\r\n- 입력 개선\r\n- 오류 수정\r\n## 설치\r\n- 제외";
        Release {
            tag_name: tag.into(),
            immutable: true,
            draft: false,
            prerelease: false,
            body: Some(body.into()),
            assets: [format!("{name}.sig"), name]
                .into_iter()
                .map(|name| Asset {
                    name,
                    state: "uploaded".into(),
                })
                .collect(),
        }
    }

    #[test]
    fn only_a_newer_signed_stable_release_is_installable() {
        let current = Version::new(0, 2, 14);
        let mut r = release("v0.2.15");
        let preview = r.preview(&current, true).unwrap();
        assert!(preview.newer && preview.can_install);
        assert_eq!(preview.notes, ["입력 개선", "오류 수정"]);
        assert!(!r.preview(&current, false).unwrap().can_install);
        for v in ["0.2.15", "0.2.16", "0.10.0", "0.2.15+local"] {
            assert!(!r.preview(&Version::parse(v).unwrap(), true).unwrap().newer);
        }
        assert!(
            r.preview(&Version::parse("0.2.15-rc.1").unwrap(), true)
                .unwrap()
                .newer
        );
        r.immutable = false;
        assert!(!r.preview(&current, true).unwrap().can_install);
        r.immutable = true;
        r.assets[0].state = "uploading".into();
        assert!(!r.preview(&current, true).unwrap().can_install);
        r.assets.remove(0);
        assert!(!r.preview(&current, true).unwrap().can_install);
    }

    #[test]
    fn reject_invalid_tags_and_unpublished_releases() {
        let current = Version::new(0, 2, 14);
        for tag in [
            "v0.2.15-beta",
            "v0.2.15+dev",
            "0.2.15",
            "v../test",
            "v0.2.15/x",
        ] {
            assert!(release(tag).preview(&current, true).is_err());
        }
        let mut r = release("v0.2.15");
        r.draft = true;
        assert!(r.preview(&current, true).is_err());
        r.draft = false;
        r.prerelease = true;
        assert!(r.preview(&current, true).is_err());
    }

    #[test]
    fn update_gate_protects_active_sessions_and_resets_after_failure() {
        let shared = Shared::default();
        shared.lock().unwrap().active = Some(crate::Session::start().0);
        assert!(Installing::start(&shared).is_err());
        shared.lock().unwrap().active = None;
        shared.lock().unwrap().capturing = true;
        assert!(Installing::start(&shared).is_err());
        shared.lock().unwrap().capturing = false;
        let installing = Installing::start(&shared).unwrap();
        assert!(Installing::start(&shared).is_err());
        drop(installing);
        assert!(!shared.lock().unwrap().updating);
    }
}
