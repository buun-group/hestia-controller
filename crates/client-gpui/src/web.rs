//! Opening a page the daemon named, such as a release's notes. The system opens whatever it is given, a program or a
//! file on a share included, so only a page on GitHub passes, which is all the daemon ever links to.

use gpui::App;

/// Where every page the daemon names is.
const GITHUB: &str = "https://github.com/";

/// Opens `url` in the browser when it is a page on GitHub, and nothing otherwise.
pub fn open(url: &str, cx: &App) {
    if allowed(url) {
        cx.open_url(url);
    }
}

fn allowed(url: &str) -> bool {
    url.starts_with(GITHUB) && url.bytes().all(|byte| byte.is_ascii_graphic())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_page_on_github_opens() {
        assert!(allowed("https://github.com/login/device"));
        for other in [
            r"\\server\share\setup.exe",
            "file:///etc/passwd",
            "C:\\Windows\\System32\\calc.exe",
            "http://github.com/x",
            "https://github.com.example.com/x",
            "https://github.com/x y",
            "",
        ] {
            assert!(!allowed(other), "{other}");
        }
    }
}
