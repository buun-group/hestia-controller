//! Whether the program on the daemon's port is this person's daemon. Any program can hold a port while the daemon is
//! stopped, so every call that carries the API token first has the other side prove it holds that token too
//! (`hestia_link::proof`). One that cannot is sent nothing. It is middleware on the client's agent, so a call added
//! later is covered without thinking of it.

use std::sync::{Arc, Mutex, PoisonError};

use hestia_proto::{CHALLENGE, HealthResponse, routes};
use ureq::http::{Request, Response, header};
use ureq::middleware::{Middleware, MiddlewareNext};
use ureq::{Agent, Body, SendBody};

use super::{ClientError, TIMEOUT};

/// Checks the daemon at one address holds one token.
#[derive(Clone)]
pub struct Own {
    /// Carries no token and no middleware, and follows no redirect.
    agent: Agent,
    base: String,
    token: String,
    /// Why the last check failed, for the error the call shows.
    why: Arc<Mutex<Option<ClientError>>>,
}

impl Own {
    /// A check of the daemon at `base` for `token`.
    pub fn new(base: &str, token: &str) -> Self {
        let agent = Agent::config_builder().timeout_global(Some(TIMEOUT)).max_redirects(0).http_status_as_error(false).build().into();
        Self { agent, base: base.to_owned(), token: token.to_owned(), why: Arc::default() }
    }

    /// Asks the program at the address to prove it holds the token.
    ///
    /// # Errors
    /// When nothing answers, what answers cannot prove it, or it holds another token.
    pub fn check(&self) -> Result<(), ClientError> {
        let outcome = self.ask();
        *self.why.lock().unwrap_or_else(PoisonError::into_inner) = outcome.clone().err();
        outcome
    }

    /// Why the last check failed, if it did.
    pub fn trouble(&self) -> Option<ClientError> {
        self.why.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn ask(&self) -> Result<(), ClientError> {
        let stranger = || ClientError::Unproven { url: self.base.clone() };
        let challenge = hestia_link::proof::challenge().ok_or_else(stranger)?;
        let mut answer = self
            .agent
            .get(format!("{}{}", self.base, routes::HEALTH))
            .header(CHALLENGE, &challenge)
            .call()
            .map_err(|_| ClientError::Unreachable { url: self.base.clone() })?;
        let proof = answer.body_mut().read_json::<HealthResponse>().ok().and_then(|health| health.proof).ok_or_else(stranger)?;
        if hestia_link::proof::proves(&self.token, &challenge, &proof) { Ok(()) } else { Err(ClientError::Unauthorized) }
    }
}

impl Middleware for Own {
    fn handle(&self, request: Request<SendBody>, next: MiddlewareNext) -> Result<Response<Body>, ureq::Error> {
        if request.headers().contains_key(header::AUTHORIZATION) {
            self.check().map_err(|error| ureq::Error::Other(Box::new(error)))?;
        }
        next.handle(request)
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    use hestia_proto::{AUTHORIZATION, BEARER};

    use super::super::ApiClient;
    use super::*;

    /// A program on a port that answers every request with what `answer` makes of the challenge, and keeps all it heard.
    fn program(answer: impl Fn(&str) -> String + Send + 'static) -> std::io::Result<(String, Arc<Mutex<String>>)> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let base = format!("http://{}", listener.local_addr()?);
        let heard = Arc::new(Mutex::new(String::new()));
        let log = Arc::clone(&heard);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut chunk = [0u8; 4096];
                let Ok(read) = stream.read(&mut chunk) else { continue };
                let request = String::from_utf8_lossy(&chunk[..read]).into_owned();
                log.lock().unwrap_or_else(PoisonError::into_inner).push_str(&request);
                let challenge = request.lines().find_map(|line| line.strip_prefix(&format!("{CHALLENGE}: "))).unwrap_or_default().to_owned();
                let body = answer(&challenge);
                let _ =
                    write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{body}", body.len());
            }
        });
        Ok((base, heard))
    }

    fn heard(log: &Arc<Mutex<String>>) -> String {
        log.lock().unwrap_or_else(PoisonError::into_inner).to_ascii_lowercase()
    }

    /// A token nobody has used before.
    fn made_up() -> String {
        hestia_link::proof::challenge().unwrap_or_default()
    }

    #[test]
    fn a_program_that_cannot_prove_itself_never_hears_the_token() -> std::io::Result<()> {
        let mine = made_up();
        let other = made_up();
        let older = |_: &str| r#"{"version":"0.2.0"}"#.to_owned();
        let liar = |_: &str| r#"{"version":"9","proof":"00"}"#.to_owned();
        let stranger = move |challenge: &str| format!(r#"{{"version":"9","proof":"{}"}}"#, hestia_link::proof::prove(&other, challenge));
        for (base, log) in [program(older)?, program(liar)?, program(stranger)?, program(|_| "hello".to_owned())?] {
            let api = ApiClient::new(base, mine.clone());
            assert!(matches!(api.snapshot(), Err(ClientError::Unproven { .. } | ClientError::Unauthorized)));
            assert!(api.open_terminal("web", 80, 24, None, None).is_err());
            let heard = heard(&log);
            assert!(heard.contains(CHALLENGE), "it was asked");
            assert!(!heard.contains(&mine) && !heard.contains(&AUTHORIZATION.to_ascii_lowercase()), "it heard: {heard}");
        }
        Ok(())
    }

    #[test]
    fn the_daemon_that_proves_itself_gets_the_call() -> std::io::Result<()> {
        let mine = made_up();
        let token = mine.clone();
        let (base, log) = program(move |challenge| format!(r#"{{"version":"9","proof":"{}","revoked":true}}"#, hestia_link::proof::prove(&token, challenge)))?;
        let _ = ApiClient::new(base, mine.clone()).snapshot();
        assert!(heard(&log).contains(&format!("{BEARER}{mine}").to_ascii_lowercase()));
        Ok(())
    }
}
