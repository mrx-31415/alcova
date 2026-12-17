//! Every error looks the same to clients. Our own trouble (disk, database) is logged, not told: it could contain paths.
use axum::extract::{FromRequest, FromRequestParts, Request, rejection::{JsonRejection, PathRejection, QueryRejection}};
use axum::http::{StatusCode, request::Parts};
use axum::response::{IntoResponse, Response};
use serde::{Serialize, de::DeserializeOwned};
use utoipa::ToSchema;

#[derive(Serialize, ToSchema, Debug)]
pub struct ProblemBody { pub error: ProblemInfo }
#[derive(Serialize, ToSchema, Debug)]
pub struct ProblemInfo {
    /// Stays the same between versions, so programs can rely on it
    #[schema(example = "not_found")] pub code: String,
    /// For people
    #[schema(example = "There is no such scene")] pub message: String,
    /// The field it is about, if there is one
    pub field: Option<String>,
}
#[derive(Debug)]
pub struct Problem { pub status: StatusCode, pub code: &'static str, pub message: String, pub field: Option<&'static str> }
pub type R<T> = Result<T, Problem>;

impl Problem {
    pub fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Self { Self { status, code, message: message.into(), field: None } }
    pub fn not_found() -> Self { Self::new(StatusCode::NOT_FOUND, "not_found", "There is nothing here, or you can't see it") }
    pub fn forbidden(m: &str) -> Self { Self::new(StatusCode::FORBIDDEN, "forbidden", m) }
    pub fn field(field: &'static str, m: impl Into<String>) -> Self { Self { field: Some(field), ..Self::new(StatusCode::BAD_REQUEST, "invalid", m) } }
}
impl From<anyhow::Error> for Problem {
    fn from(e: anyhow::Error) -> Self {
        let e = match e.downcast::<Problem>() { Ok(p) => return p, Err(e) => e };
        // Trouble with the database or the disk is ours; everything else is something the caller can change.
        if e.chain().any(|c| c.is::<rusqlite::Error>() || c.is::<std::io::Error>() || c.is::<tokio::task::JoinError>()) {
            tracing::error!("{e:#}");
            return Self::new(StatusCode::INTERNAL_SERVER_ERROR, "server_error", "Something went wrong in the server. Its log says what");
        }
        Self::new(StatusCode::BAD_REQUEST, "invalid", format!("{e:#}"))
    }
}
impl std::fmt::Display for Problem { fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { f.write_str(&self.message) } }
impl std::error::Error for Problem {}
impl IntoResponse for Problem {
    fn into_response(self) -> Response { (self.status, axum::Json(ProblemBody { error: ProblemInfo { code: self.code.into(), message: self.message, field: self.field.map(Into::into) } })).into_response() }
}

// Axum's own, but with errors that look like ours.
pub struct Json<T>(pub T);
pub struct Path<T>(pub T);
pub struct Query<T>(pub T);
fn refuse(status: StatusCode, m: String) -> Problem { Problem::new(status, "invalid", m) }
impl<S: Send + Sync, T: DeserializeOwned> FromRequest<S> for Json<T> {
    type Rejection = Problem;
    async fn from_request(r: Request, s: &S) -> R<Self> {
        let axum::Json(v) = axum::Json::<serde_json::Value>::from_request(r, s).await.map_err(|e: JsonRejection| refuse(e.status(), e.body_text()))?;
        // A list would be read by position, and an empty one as if nothing was asked.
        if !v.is_object() { return Err(refuse(StatusCode::UNPROCESSABLE_ENTITY, "The body has to be an object: {…}".into())); }
        serde_json::from_value(v).map(Self).map_err(|e| refuse(StatusCode::UNPROCESSABLE_ENTITY, e.to_string()))
    }
}
impl<S: Send + Sync, T: DeserializeOwned + Send> FromRequestParts<S> for Path<T> {
    type Rejection = Problem;
    async fn from_request_parts(p: &mut Parts, s: &S) -> R<Self> { axum::extract::Path::from_request_parts(p, s).await.map(|j| Self(j.0)).map_err(|e: PathRejection| refuse(e.status(), e.body_text())) }
}
impl<S: Send + Sync, T: DeserializeOwned> FromRequestParts<S> for Query<T> {
    type Rejection = Problem;
    async fn from_request_parts(p: &mut Parts, s: &S) -> R<Self> { axum::extract::Query::from_request_parts(p, s).await.map(|j| Self(j.0)).map_err(|e: QueryRejection| refuse(e.status(), e.body_text())) }
}
impl<T: Serialize> IntoResponse for Json<T> { fn into_response(self) -> Response { axum::Json(self.0).into_response() } }
