//! "Report a problem": the address of GitHub's bug report form, filled in with
//! what Syphra knows about itself. Only its version, yt-dlp's and the system go
//! in: nothing about downloads, links, files or errors, which can be personal.
//! GitHub fills in only text fields from the address, so how Syphra was
//! installed (a list to choose from) is left to the person reporting.

/// Where new issues are opened, with the bug report form (its field ids are in
/// `.github/ISSUE_TEMPLATE/bug_report.yml`).
const NEW_BUG_REPORT: &str =
    "https://github.com/Meow-011/Syphra/issues/new?template=bug_report.yml";

/// What the form gets filled in with. What isn't known stays empty, for the
/// person reporting to fill in.
#[derive(Debug, Clone, Copy, Default)]
pub struct ReportFacts<'a> {
    pub version: &'a str,
    pub yt_dlp: Option<&'a str>,
    /// Such as "Windows 11 24H2 (build 26100), x86_64".
    pub system: Option<&'a str>,
}

pub fn bug_report_url(facts: &ReportFacts<'_>) -> String {
    let mut url = NEW_BUG_REPORT.to_owned();
    let fields = [
        ("syphra-version", Some(facts.version)),
        ("ytdlp-version", facts.yt_dlp),
        ("system", facts.system),
    ];
    for (id, value) in fields {
        if let Some(value) = value.map(str::trim).filter(|v| plain(v)) {
            url.push('&');
            url.push_str(id);
            url.push('=');
            url.push_str(&encode(value));
        }
    }
    url
}

/// The name of a Linux system from `/etc/os-release`, such as
/// "Ubuntu 24.04.1 LTS".
pub fn os_release_name(text: &str) -> Option<String> {
    text.lines()
        .find_map(|line| line.strip_prefix("PRETTY_NAME="))
        .map(|value| value.trim().trim_matches(['"', '\'']).trim().to_owned())
        .filter(|name| !name.is_empty())
}

/// A short value of ordinary characters, as versions and system names are.
/// Anything else is left out rather than sent.
fn plain(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 80
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || " .,()+-_/".contains(c))
}

/// Percent-encoding for a query value: everything but unreserved characters.
fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len() * 3);
    for b in value.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_form_gets_only_what_syphra_knows() {
        let url = bug_report_url(&ReportFacts {
            version: "1.2.0",
            yt_dlp: Some("2026.12.20"),
            system: Some("Windows 11 24H2 (build 26100), x86_64"),
        });
        assert_eq!(
            url,
            "https://github.com/Meow-011/Syphra/issues/new?template=bug_report.yml\
             &syphra-version=1.2.0&ytdlp-version=2026.12.20\
             &system=Windows%2011%2024H2%20%28build%2026100%29%2C%20x86_64"
        );
    }

    #[test]
    fn unknown_or_odd_values_stay_out() {
        let url = bug_report_url(&ReportFacts {
            version: "1.2.0",
            yt_dlp: Some("2026.12.20 <b>"),
            system: Some("Evil\n&title=x"),
        });
        assert!(
            url.ends_with("bug_report.yml&syphra-version=1.2.0"),
            "{url}"
        );
    }

    #[test]
    fn linux_names_come_from_os_release() {
        let text = "NAME=\"Ubuntu\"\nVERSION_ID=\"24.04\"\nPRETTY_NAME=\"Ubuntu 24.04.1 LTS\"\nID=ubuntu\n";
        assert_eq!(os_release_name(text).as_deref(), Some("Ubuntu 24.04.1 LTS"));
        assert_eq!(
            os_release_name("PRETTY_NAME=Fedora Linux 41").as_deref(),
            Some("Fedora Linux 41")
        );
        assert_eq!(os_release_name("PRETTY_NAME=\"\"\n"), None);
        assert_eq!(os_release_name("NAME=Arch\n"), None);
    }
}
