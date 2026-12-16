//! Run at login: the per-user `Run` key starts the app with `--minimized`.

#[cfg(windows)]
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Add or remove the login entry named `name` for the running executable.
#[cfg(windows)]
pub fn set(name: &str, enabled: bool) -> anyhow::Result<()> {
    use windows::Win32::System::Registry::{
        HKEY_CURRENT_USER, REG_SZ, RegDeleteKeyValueW, RegSetKeyValueW,
    };
    use windows::core::PCWSTR;

    let key = wide(RUN_KEY);
    let value = wide(name);
    if enabled {
        let exe = std::env::current_exe()?;
        let command = wide(&format!("\"{}\" --minimized", exe.display()));
        // SAFETY: valid NUL-terminated strings; the data length is in bytes.
        let status = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                PCWSTR(key.as_ptr()),
                PCWSTR(value.as_ptr()),
                REG_SZ.0,
                Some(command.as_ptr().cast()),
                (command.len() * 2) as u32,
            )
        };
        status.ok()?;
    } else {
        // SAFETY: as above. A missing value is fine: the entry is gone either way.
        let status = unsafe {
            RegDeleteKeyValueW(
                HKEY_CURRENT_USER,
                PCWSTR(key.as_ptr()),
                PCWSTR(value.as_ptr()),
            )
        };
        if status.is_err() && status != windows::Win32::Foundation::ERROR_FILE_NOT_FOUND {
            status.ok()?;
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn set(_name: &str, _enabled: bool) -> anyhow::Result<()> {
    Ok(())
}

#[cfg(all(test, windows))]
mod tests {
    /// Writes and removes a throwaway login entry in HKCU\...\Run.
    #[test]
    #[ignore = "touches the user's login entries; run on purpose"]
    fn adds_and_removes_the_login_entry() {
        let name = format!("veelume-shell-test-{}", std::process::id());
        super::set(&name, true).unwrap();
        let output = std::process::Command::new("reg")
            .args(["query", &format!(r"HKCU\{}", super::RUN_KEY), "/v", &name])
            .output()
            .unwrap();
        let listed = String::from_utf8_lossy(&output.stdout).contains("--minimized");
        super::set(&name, false).unwrap();
        super::set(&name, false).unwrap(); // removing twice is fine
        assert!(listed, "the entry was not written");
    }
}
