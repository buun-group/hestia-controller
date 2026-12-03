//! GitHub's side of the device flow: ask for a code, ask whether it was entered, and read who the token belongs to.
//! Calls block; callers run them on the blocking pool.

use hestia_net::{Client, NetError, Pin, Trust};
use serde::Deserialize;

/// Where the device flow runs.
const LOGIN: &str = "https://github.com";
const DEVICE_CODE: &str = "/login/device/code";
const ACCESS_TOKEN: &str = "/login/oauth/access_token";
/// GitHub's API, for the account the token belongs to.
const API: &str = "https://api.github.com";
const USER: &str = "/user";
const ORGS: &str = "/user/orgs?per_page=100";
/// What the token may do: clone and push repositories, private ones included; push workflow files; list the
/// organisations.
const SCOPES: &str = "repo workflow read:org";
/// The device flow's grant type.
const GRANT: &str = "urn:ietf:params:oauth:grant-type:device_code";
/// What `slow_down` adds to the wait between polls, in seconds, when GitHub names no new one.
const SLOW_DOWN: u64 = 5;
/// The user agent GitHub asks for: generic, nothing about the lab.
const USER_AGENT: &str = "hestia-controller";
/// GitHub's status for a client id it does not know.
const NOT_FOUND: u16 = 404;

/// GitHub's answer to asking for a code.
#[derive(Deserialize)]
pub struct Started {
    /// What the daemon polls with; never shown.
    pub device_code: String,
    /// What the owner types.
    pub user_code: String,
    /// Where they type it.
    pub verification_uri: String,
    /// Seconds until the code stops working.
    pub expires_in: i64,
    /// Seconds between polls.
    pub interval: Option<u64>,
}

/// GitHub's answer to asking whether the code was entered.
#[derive(Deserialize)]
struct Polled {
    access_token: Option<String>,
    error: Option<String>,
    error_description: Option<String>,
    interval: Option<u64>,
}

/// What a poll means.
#[derive(Debug, PartialEq, Eq)]
pub enum Next {
    /// Signed in: the token.
    Token(String),
    /// Not yet.
    Wait,
    /// Not yet, and poll this many seconds apart.
    Slower(u64),
    /// Over, and why.
    Stop(String),
}

impl Polled {
    fn next(self, interval: u64) -> Next {
        if let Some(token) = self.access_token.filter(|token| !token.is_empty()) {
            return Next::Token(token);
        }
        match self.error.as_deref() {
            Some("authorization_pending") => Next::Wait,
            Some("slow_down") => Next::Slower(self.interval.unwrap_or(interval + SLOW_DOWN)),
            Some("expired_token") => Next::Stop("The code expired before it was entered. Sign in again.".to_owned()),
            Some("access_denied") => Next::Stop("Sign-in was cancelled on GitHub.".to_owned()),
            _ => Next::Stop(self.error_description.unwrap_or_else(|| "GitHub refused the sign-in. Try again.".to_owned())),
        }
    }
}

/// Asks GitHub for a code for the OAuth app `client_id`.
///
/// # Errors
/// When GitHub cannot be reached or refuses, in words that say what to fix.
pub fn request_code(client_id: &str) -> Result<Started, String> {
    let answer = login().and_then(|login| login.post(DEVICE_CODE, &[("client_id", client_id), ("scope", SCOPES)])).map_err(|error| refused(&error))?;
    serde_json::from_value(answer).map_err(|_| "GitHub gave no code. Check the OAuth app has device flow turned on.".to_owned())
}

/// Asks GitHub whether the code was entered; `interval` is the wait so far, for `slow_down`.
///
/// # Errors
/// When GitHub cannot be reached; the caller tries again.
pub fn poll(client_id: &str, device_code: &str, interval: u64) -> Result<Next, NetError> {
    let answer = login()?.post(ACCESS_TOKEN, &[("client_id", client_id), ("device_code", device_code), ("grant_type", GRANT)])?;
    let polled: Polled = serde_json::from_value(answer).map_err(|error| NetError::Unreadable(error.to_string()))?;
    Ok(polled.next(interval))
}

/// The token's login and the organisations it reaches.
///
/// # Errors
/// When GitHub cannot be reached or refuses the token.
pub fn whoami(token: &str) -> Result<(String, Vec<String>), NetError> {
    let api = Client::new(API, Trust::new(Pin::Public))?
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .header("User-Agent", USER_AGENT)
        .header("Authorization", &format!("Bearer {token}"));
    let user = api.get(USER)?;
    let login = user["login"].as_str().ok_or_else(|| NetError::Unreadable("no login in the answer".to_owned()))?.to_owned();
    let orgs = api.get(ORGS)?.as_array().map(|orgs| orgs.iter().filter_map(|org| org["login"].as_str().map(str::to_owned)).collect()).unwrap_or_default();
    Ok((login, orgs))
}

/// Why GitHub would not start a sign-in.
fn refused(error: &NetError) -> String {
    match error {
        NetError::Status { code: NOT_FOUND, .. } => {
            "GitHub does not know this client id. Check [github] client_id is the app's Client ID (Iv...), not its numeric App ID.".to_owned()
        }
        NetError::Status { body, .. } if body.contains("device_flow_disabled") => {
            "The GitHub app has device flow off. Tick Enable Device Flow in its settings on GitHub.".to_owned()
        }
        other => format!("GitHub would not start a sign-in: {other}."),
    }
}

/// github.com, for the device flow; it answers JSON when asked.
fn login() -> Result<Client, NetError> {
    Ok(Client::new(LOGIN, Trust::new(Pin::Public))?.header("Accept", "application/json").header("User-Agent", USER_AGENT))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn polled(json: &str) -> Result<Polled, serde_json::Error> {
        serde_json::from_str(json)
    }

    #[test]
    fn polls_read_as_github_means_them() -> Result<(), serde_json::Error> {
        assert_eq!(polled(r#"{"access_token":"gho_x","token_type":"bearer","scope":"repo"}"#)?.next(5), Next::Token("gho_x".to_owned()));
        assert_eq!(polled(r#"{"error":"authorization_pending"}"#)?.next(5), Next::Wait);
        assert_eq!(polled(r#"{"error":"slow_down","interval":10}"#)?.next(5), Next::Slower(10));
        assert_eq!(polled(r#"{"error":"slow_down"}"#)?.next(5), Next::Slower(10));
        assert!(matches!(polled(r#"{"error":"access_denied"}"#)?.next(5), Next::Stop(reason) if reason.contains("cancelled")));
        assert!(matches!(polled(r#"{"error":"expired_token"}"#)?.next(5), Next::Stop(reason) if reason.contains("expired")));
        Ok(())
    }

    #[test]
    fn refusals_say_what_to_fix() {
        assert!(refused(&NetError::Status { code: 404, body: String::new() }).contains("client id"));
        assert!(refused(&NetError::Status { code: 400, body: r#"{"error":"device_flow_disabled"}"#.to_owned() }).contains("Enable Device Flow"));
    }
}
