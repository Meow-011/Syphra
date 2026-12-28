//! What "Report a problem" fills in about the computer (`syphra_core::report`
//! makes the address).

/// The system's name and version, and the processor's kind: "Windows 11 24H2
/// (build 26100), x86_64", "macOS 15.2, aarch64", "Ubuntu 24.04.1 LTS, x86_64".
/// Reads a file or the registry, or runs `sw_vers`: call it off the async threads.
pub fn system_name() -> Option<String> {
    os_name().map(|name| format!("{name}, {}", std::env::consts::ARCH))
}

#[cfg(windows)]
fn os_name() -> Option<String> {
    let build: u32 = windows_version_value("CurrentBuildNumber")?
        .trim()
        .parse()
        .ok()?;
    // ProductName still says Windows 10 on Windows 11, whose builds start at
    // 22000. On a server it's right: "Windows Server 2022 Datacenter".
    let name = match windows_version_value("ProductName") {
        Some(product) if product.starts_with("Windows Server") => product,
        _ if build >= 22_000 => "Windows 11".to_owned(),
        _ => "Windows 10".to_owned(),
    };
    Some(match windows_version_value("DisplayVersion") {
        Some(release) => format!("{name} {} (build {build})", release.trim()),
        None => format!("{name} (build {build})"),
    })
}

/// A text value under HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion.
#[cfg(windows)]
fn windows_version_value(name: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    let key: Vec<u16> = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\0"
        .encode_utf16()
        .collect();
    let value: Vec<u16> = name.encode_utf16().chain([0]).collect();
    let mut buf = [0u16; 128];
    let mut bytes = std::mem::size_of_val(&buf) as u32;
    // SAFETY: both names end in NUL, and the buffer's size in bytes is given.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if status != 0 {
        return None;
    }
    // The size counts the closing NUL.
    let len = (bytes as usize / 2).saturating_sub(1).min(buf.len());
    Some(String::from_utf16_lossy(&buf[..len])).filter(|v| !v.is_empty())
}

#[cfg(target_os = "macos")]
fn os_name() -> Option<String> {
    let out = std::process::Command::new("/usr/bin/sw_vers")
        .arg("-productVersion")
        .output()
        .ok()?;
    let version = String::from_utf8(out.stdout).ok()?.trim().to_owned();
    (!version.is_empty()).then(|| format!("macOS {version}"))
}

#[cfg(target_os = "linux")]
fn os_name() -> Option<String> {
    let text = std::fs::read_to_string("/etc/os-release")
        .or_else(|_| std::fs::read_to_string("/usr/lib/os-release"))
        .ok()?;
    syphra_core::report::os_release_name(&text)
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn os_name() -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    #[test]
    #[cfg(windows)]
    fn windows_names_its_version() {
        let name = super::system_name().expect("a name from the registry");
        println!("{name}");
        assert!(name.starts_with("Windows "), "{name}");
        assert!(name.contains("(build "), "{name}");
    }
}
