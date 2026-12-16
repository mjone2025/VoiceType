use crate::Result;
use std::{ffi::OsStr, path::Path};
use windows_registry::CURRENT_USER;

// Match the per-user entry removed by the Tauri NSIS uninstaller.
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const FLAG: &str = "--autostart";
const READ: &str = "Windows 시작 프로그램 설정을 확인할 수 없습니다.";
const WRITE: &str = "Windows 시작 프로그램 설정을 변경하지 못했습니다.";
const CONFLICT: &str = "같은 이름의 다른 시작 프로그램이 등록되어 있습니다.";

pub fn is_login(args: impl IntoIterator<Item = impl AsRef<OsStr>>) -> bool {
    args.into_iter().skip(1).any(|arg| arg.as_ref() == FLAG)
}

fn command(exe: &Path) -> Result<String> {
    let path = exe.to_str().ok_or(READ)?;
    let command = format!("\"{path}\" {FLAG}");
    if !exe.is_absolute() || path.contains(['"', '\0']) || command.encode_utf16().count() > 260 {
        return Err("설치 경로를 확인하세요. Windows 시작 프로그램에 등록할 수 없습니다.");
    }
    Ok(command)
}

fn registered(path: &str, name: &str, command: &str) -> Result<bool> {
    match CURRENT_USER.open(path).and_then(|key| key.get_string(name)) {
        Ok(value) if value.eq_ignore_ascii_case(command) => Ok(true),
        Ok(_) => Err(CONFLICT),
        Err(e) if std::io::Error::from(e.clone()).kind() == std::io::ErrorKind::NotFound => {
            Ok(false)
        }
        Err(_) => Err(READ),
    }
}

pub fn enabled(name: &str) -> Result<bool> {
    let exe = std::env::current_exe().map_err(|_| READ)?;
    registered(RUN, name, &command(&exe)?)
}

fn set(path: &str, name: &str, command: &str, enabled: bool) -> Result<()> {
    if registered(path, name, command)? == enabled {
        return Ok(());
    }
    let key = CURRENT_USER.create(path).map_err(|_| WRITE)?;
    if enabled {
        key.set_string(name, command)
    } else {
        key.remove_value(name)
    }
    .map_err(|_| WRITE)
}

// Apply only an explicit change. If the rest of Save fails, restore the prior entry.
pub fn save_with(
    name: &str,
    change: Option<bool>,
    save: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let Some(wanted) = change else { return save() };
    let exe = std::env::current_exe().map_err(|_| READ)?;
    apply(RUN, name, &command(&exe)?, wanted, save)
}

fn apply(
    path: &str,
    name: &str,
    command: &str,
    wanted: bool,
    save: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let previous = registered(path, name, command)?;
    if previous == wanted {
        return save();
    }
    set(path, name, command, wanted)?;
    if let Err(error) = save() {
        set(path, name, command, previous)?;
        return Err(error);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_flag_is_explicit_and_paths_are_quoted() {
        assert!(!is_login(["VoiceType.exe"]));
        assert!(!is_login(["VoiceType.exe", "--autostart-other"]));
        assert!(is_login(["VoiceType.exe", FLAG]));
        assert_eq!(
            command(Path::new(r"C:\내 앱\VoiceType.exe")).unwrap(),
            r#""C:\내 앱\VoiceType.exe" --autostart"#
        );
        assert!(command(Path::new("relative.exe")).is_err());
        assert!(command(Path::new(&format!(r"C:\{}.exe", "A".repeat(260)))).is_err());
    }

    #[test]
    fn opt_in_and_rollback_leave_unrelated_values_alone() {
        // Never exercise the real Windows startup list in unit tests.
        let path = format!(r"Software\VoiceTypeStartupTest-{}", std::process::id());
        let key = CURRENT_USER
            .options()
            .read()
            .write()
            .create()
            .volatile()
            .open(&path)
            .unwrap();
        let name = "Test";
        let cmd = "test value";
        assert_eq!(registered(&path, name, cmd), Ok(false));
        assert_eq!(
            apply(&path, name, cmd, true, || Err("failed")),
            Err("failed")
        );
        assert_eq!(registered(&path, name, cmd), Ok(false));
        apply(&path, name, cmd, true, || Ok(())).unwrap();
        assert_eq!(registered(&path, name, cmd), Ok(true));
        assert_eq!(
            apply(&path, name, cmd, false, || Err("failed")),
            Err("failed")
        );
        assert_eq!(registered(&path, name, cmd), Ok(true));
        apply(&path, name, cmd, false, || Ok(())).unwrap();
        assert_eq!(registered(&path, name, cmd), Ok(false));
        key.set_string(name, "another program").unwrap();
        assert_eq!(apply(&path, name, cmd, true, || Ok(())), Err(CONFLICT));
        assert_eq!(key.get_string(name).unwrap(), "another program");
        drop(key);
        CURRENT_USER.remove_tree(path).unwrap();
    }
}
