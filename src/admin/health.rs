//! Health check endpoint.

use reqwest::Method;

use crate::client::SearchcraftClient;
use crate::error;
use crate::transport::Auth;

use super::types::HealthCheckResponse;

impl SearchcraftClient {
    /// Checks that the Searchcraft instance is reachable and healthy.
    ///
    /// A healthy node reports `"ok"` in
    /// [`HealthCheckResponse::data`](super::types::HealthCheckResponse::data).
    ///
    /// `GET /healthcheck`. The route is public: the read key is sent when one
    /// is configured, and no `Authorization` header otherwise, so this works
    /// with any configuration.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Network`](crate::Error::Network) if the instance is
    /// unreachable.
    pub async fn health_check(&self) -> error::Result<HealthCheckResponse> {
        self.transport
            .request_with_auth(Method::GET, "healthcheck", Auth::Public, None::<&()>)
            .await
    }
}
