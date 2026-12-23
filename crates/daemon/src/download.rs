//! `POST /v1/updates/download`: fetches this machine's installer for a release, checked against the release's
//! `SHA256SUMS` (`hestia_net::installer`), into `updates/` in the data folder. A window from this release on fetches its
//! own; this stays for the older ones that ask.

use axum::Json;
use axum::http::StatusCode;
use hestia_net::installer::{self, InstallerError};
use hestia_proto::{UpdateDownload, UpdateDownloadRequest};

use crate::api::ApiError;
use crate::paths;

/// The folder under the data folder.
const FOLDER: &str = "updates";

/// `POST /v1/updates/download`.
pub async fn route(Json(request): Json<UpdateDownloadRequest>) -> Result<Json<UpdateDownload>, ApiError> {
    let folder =
        paths::data_dir().ok_or_else(|| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "there is no home folder to save the update in.".to_owned()))?.join(FOLDER);
    let saved = tokio::task::spawn_blocking(move || installer::fetch(hestia_proto::REPOSITORY, &request.version, &folder))
        .await
        .map_err(|error| ApiError(StatusCode::INTERNAL_SERVER_ERROR, format!("the download stopped: {error}.")))?
        .map_err(|error| ApiError(status(&error), error.to_string()))?;
    tracing::info!(path = %saved.path.display(), "downloaded and checked an update");
    Ok(Json(UpdateDownload { path: saved.path.display().to_string(), opens: saved.opens }))
}

fn status(error: &InstallerError) -> StatusCode {
    match error {
        InstallerError::BadVersion(_) => StatusCode::BAD_REQUEST,
        InstallerError::Missing { .. } => StatusCode::NOT_FOUND,
        InstallerError::Untrusted(_) | InstallerError::Net(_) => StatusCode::BAD_GATEWAY,
        InstallerError::Save { .. } => StatusCode::INTERNAL_SERVER_ERROR,
    }
}
