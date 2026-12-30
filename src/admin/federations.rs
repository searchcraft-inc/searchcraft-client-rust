//! Federation management endpoints.
//!
//! A federation groups several indices so they can be searched as one with
//! [`search_federation`](SearchcraftClient::search_federation). Federations are
//! created through the Searchcraft dashboard rather than this API.

use reqwest::Method;

use crate::client::SearchcraftClient;
use crate::config::Operation;
use crate::error;

use super::types::{Federation, FederationCapabilities, FederationRequest, FederationStats};

impl SearchcraftClient {
    /// Lists every federation visible to the key.
    ///
    /// `GET /federation`
    ///
    /// # Errors
    ///
    /// Returns [`Error::Configuration`](crate::Error::Configuration) if no read
    /// key is configured, or [`Error::Authentication`](crate::Error::Authentication)
    /// if the key is rejected.
    pub async fn list_federations(&self) -> error::Result<Vec<Federation>> {
        self.transport
            .request_data(Method::GET, "federation", Operation::Read, None::<&()>)
            .await
    }

    /// Gets the configuration for a specific federation.
    ///
    /// `GET /federation/{federation_name}`
    ///
    /// # Errors
    ///
    /// Returns [`Error::Configuration`](crate::Error::Configuration) if no read
    /// key is configured, or [`Error::NotFound`](crate::Error::NotFound) if the
    /// federation does not exist.
    pub async fn get_federation(&self, federation_name: &str) -> error::Result<Federation> {
        let path = format!("federation/{federation_name}");
        self.transport
            .request_data(Method::GET, &path, Operation::Read, None::<&()>)
            .await
    }

    /// Lists the federations belonging to an organization.
    ///
    /// `GET /federation/organization/{organization_id}`
    ///
    /// Uses the ingest key: the engine requires the `MODIFY_DOCUMENTS`
    /// permission for this route.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Configuration`](crate::Error::Configuration) if no
    /// ingest key is configured, or [`Error::NotFound`](crate::Error::NotFound)
    /// if the organization does not exist.
    pub async fn list_federations_by_organization(
        &self,
        organization_id: &str,
    ) -> error::Result<Vec<Federation>> {
        let path = format!("federation/organization/{organization_id}");
        self.transport
            .request_data(Method::GET, &path, Operation::Write, None::<&()>)
            .await
    }

    /// Lists the index names that make up a federation.
    ///
    /// `GET /federation/{federation_name}/indices`
    ///
    /// # Errors
    ///
    /// Returns [`Error::Configuration`](crate::Error::Configuration) if no read
    /// key is configured, or [`Error::NotFound`](crate::Error::NotFound) if the
    /// federation does not exist.
    pub async fn list_federation_indices(
        &self,
        federation_name: &str,
    ) -> error::Result<Vec<String>> {
        let path = format!("federation/{federation_name}/indices");
        self.transport
            .request_data(Method::GET, &path, Operation::Read, None::<&()>)
            .await
    }

    /// Creates a federation.
    ///
    /// `POST /federation`
    ///
    /// # Errors
    ///
    /// Returns [`Error::Configuration`](crate::Error::Configuration) if no
    /// ingest key is configured, or
    /// [`Error::Validation`](crate::Error::Validation) if the request is
    /// rejected — including when a federation of that name already exists.
    pub async fn create_federation(
        &self,
        request: &FederationRequest,
    ) -> error::Result<serde_json::Value> {
        self.transport
            .request_data(Method::POST, "federation", Operation::Write, Some(request))
            .await
    }

    /// Updates an existing federation.
    ///
    /// `PUT /federation/{federation_name}`
    ///
    /// Uses the admin key: the engine accepts an update only from a key scoped
    /// to the federation or one holding `MODIFY_AUTH`, and an unscoped ingest
    /// key is neither.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Configuration`](crate::Error::Configuration) if no
    /// admin key is configured, or
    /// [`Error::NotFound`](crate::Error::NotFound) if the federation does not
    /// exist.
    pub async fn update_federation(
        &self,
        federation_name: &str,
        request: &FederationRequest,
    ) -> error::Result<serde_json::Value> {
        let path = format!("federation/{federation_name}");
        self.transport
            .request_data(Method::PUT, &path, Operation::Admin, Some(request))
            .await
    }

    /// Deletes a federation.
    ///
    /// The federated indices themselves are left in place.
    ///
    /// `DELETE /federation/{federation_name}`
    ///
    /// Uses the admin key, for the same reason as
    /// [`update_federation`](Self::update_federation).
    ///
    /// # Errors
    ///
    /// Returns [`Error::Configuration`](crate::Error::Configuration) if no
    /// admin key is configured, or
    /// [`Error::NotFound`](crate::Error::NotFound) if the federation does not
    /// exist.
    pub async fn delete_federation(&self, federation_name: &str) -> error::Result<String> {
        let path = format!("federation/{federation_name}");
        self.transport
            .request_data(Method::DELETE, &path, Operation::Admin, None::<&()>)
            .await
    }

    /// Gets document counts for a federation, in total and per member index.
    ///
    /// `GET /federation/{federation_name}/stats`
    ///
    /// # Errors
    ///
    /// Returns [`Error::Configuration`](crate::Error::Configuration) if no read
    /// key is configured, or [`Error::NotFound`](crate::Error::NotFound) if the
    /// federation does not exist.
    pub async fn get_federation_stats(
        &self,
        federation_name: &str,
    ) -> error::Result<FederationStats> {
        let path = format!("federation/{federation_name}/stats");
        self.transport
            .request_data(Method::GET, &path, Operation::Read, None::<&()>)
            .await
    }

    /// Reports which AI capabilities are configured for a federation.
    ///
    /// The flags describe the federation's own `ai_enabled` and `ai` settings,
    /// never its member indices'. Check
    /// [`search_summary_configured`](super::types::AiCapabilities::search_summary_configured)
    /// before calling [`search_federation_summary`](Self::search_federation_summary).
    /// Added in engine 0.12.0.
    ///
    /// `GET /federation/{federation_name}/capabilities`
    ///
    /// Uses the read key, which must be a read key created for this
    /// federation.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Configuration`](crate::Error::Configuration) if no read
    /// key is configured, or
    /// [`Error::Authentication`](crate::Error::Authentication) if the key is not
    /// scoped to the federation (with auth enabled the engine also answers this
    /// way for a federation that does not exist).
    pub async fn get_federation_capabilities(
        &self,
        federation_name: &str,
    ) -> error::Result<FederationCapabilities> {
        let path = format!("federation/{federation_name}/capabilities");
        self.transport
            .request_data(Method::GET, &path, Operation::Read, None::<&()>)
            .await
    }
}
