//! Status-aware HTTP redirects.
use crate::{ApiOutput, OperationDoc, Schemas};
use axum::{
    http::{StatusCode, Uri, header},
    response::{IntoResponse, Response},
};

/// A redirect whose status and Location header are part of its type and
/// OpenAPI contract. Use a parsed [`Uri`] for a dynamic location.
pub struct RedirectTo<const CODE: u16>(Uri);

impl<const CODE: u16> RedirectTo<CODE> {
    const STATUS: StatusCode = match CODE {
        301 => StatusCode::MOVED_PERMANENTLY,
        302 => StatusCode::FOUND,
        303 => StatusCode::SEE_OTHER,
        307 => StatusCode::TEMPORARY_REDIRECT,
        308 => StatusCode::PERMANENT_REDIRECT,
        _ => panic!("RedirectTo supports HTTP 301, 302, 303, 307 and 308"),
    };

    pub fn new(location: Uri) -> Self {
        Self(location)
    }
    pub fn to_static(location: &'static str) -> Self {
        Self(Uri::from_static(location))
    }
}
impl<const CODE: u16> IntoResponse for RedirectTo<CODE> {
    fn into_response(self) -> Response {
        (Self::STATUS, [(header::LOCATION, self.0.to_string())]).into_response()
    }
}
impl<const CODE: u16> ApiOutput for RedirectTo<CODE> {
    fn describe_output(op: &mut OperationDoc, _: &mut Schemas) {
        op.redirect(Some(Self::STATUS.as_u16()));
    }
}
