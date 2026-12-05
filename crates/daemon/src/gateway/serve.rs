//! Serves the streams paired apps open through the gateway with the same router as the loopback API, so every route,
//! terminal and audit row works the same. Each stream arrives as one end of an in-memory pipe. The app holds no API
//! token: a stream exists only inside a session with a paired app's key, so the daemon adds its own token here.

use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::{HeaderValue, header};
use tokio::io::DuplexStream;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use crate::api::{self, AppState};

/// The streams paired apps open, as connections for the API to serve.
struct Streams(UnboundedReceiver<DuplexStream>);

impl axum::serve::Listener for Streams {
    type Io = DuplexStream;
    type Addr = ();

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        match self.0.recv().await {
            Some(stream) => (stream, ()),
            // The hub is gone, so no stream will come again.
            None => std::future::pending().await,
        }
    }

    fn local_addr(&self) -> std::io::Result<Self::Addr> {
        Ok(())
    }
}

/// Starts serving tunneled streams, and answers where to hand each one.
pub fn start(state: AppState) -> UnboundedSender<DuplexStream> {
    let (streams, arrivals) = unbounded_channel();
    let token: Arc<str> = Arc::clone(&state.token);
    let router = api::router(state).layer(axum::middleware::map_request_with_state(token, with_token));
    tokio::spawn(async move {
        if let Err(error) = axum::serve(Streams(arrivals), router).await {
            tracing::warn!(%error, "the gateway's streams stopped being served");
        }
    });
    streams
}

/// Puts the daemon's own token on a tunneled request, in place of whatever it carried.
async fn with_token(State(token): State<Arc<str>>, mut request: Request) -> Request {
    if let Ok(value) = HeaderValue::from_str(&format!("Bearer {token}")) {
        request.headers_mut().insert(header::AUTHORIZATION, value);
    }
    request
}
