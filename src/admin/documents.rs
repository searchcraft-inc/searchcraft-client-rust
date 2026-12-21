//! Document management endpoints.
//!
//! Every method here needs an ingest key except
//! [`get_document`](SearchcraftClient::get_document), which reads.
//!
//! Writes are buffered by the engine until they are committed, either by the
//! index's `auto_commit_delay` or explicitly via
//! [`commit_transaction`](SearchcraftClient::commit_transaction).

use std::collections::HashSet;

use reqwest::Method;
use serde::Serialize;

use crate::client::SearchcraftClient;
use crate::config::Operation;
use crate::error;
use crate::search::query::escape;
use crate::search::types::{OccurMode, QueryPayload, SearchHit, SearchQuery};

use super::types::{DocumentDeleteDetail, DocumentDeleteResponse};

/// `limit` sent with every delete by your own id. The engine deletes only the
/// first `limit` matches of a query; 10,000 is the page size it uses itself
/// for field-match deletes, and covers documents inserted more than once under
/// the same id.
const DELETE_BY_ID_LIMIT: u32 = 10_000;

/// Most ids sent in one request by
/// [`batch_delete_documents`](SearchcraftClient::batch_delete_documents).
const MAX_IDS_PER_DELETE: usize = 1_000;

/// Body for `DELETE /index/{index}/documents/query`.
#[derive(Serialize)]
struct DeleteByQueryBody {
    query: QueryPayload,
    limit: u32,
}

/// The `exact` query text matching one value of the `id` field.
fn id_clause(id: &str) -> String {
    format!("id:{}", escape(id))
}

/// Writes an id as the text the query language compares with the `id` field.
fn id_text(id: &impl Serialize) -> error::Result<String> {
    let invalid = || error::Error::Validation {
        message: "document ids must be strings, numbers or booleans".into(),
        field: Some("document_ids".into()),
    };
    match serde_json::to_value(id).map_err(|_| invalid())? {
        serde_json::Value::String(text) => Ok(text),
        serde_json::Value::Number(number) => Ok(number.to_string()),
        serde_json::Value::Bool(flag) => Ok(flag.to_string()),
        _ => Err(invalid()),
    }
}

impl SearchcraftClient {
    /// Inserts a single document into an index.
    ///
    /// The document must include an `id` field. Sends the document wrapped
    /// in a single-element array to `POST /index/{index_name}/documents`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Configuration`](crate::Error::Configuration) if no
    /// ingest key is configured, [`Error::NotFound`](crate::Error::NotFound)
    /// if the index does not exist, or
    /// [`Error::Validation`](crate::Error::Validation) if the document does not
    /// match the index schema.
    pub async fn insert_document(
        &self,
        index_name: &str,
        document: &serde_json::Value,
    ) -> error::Result<String> {
        let path = format!("index/{index_name}/documents");
        let body = vec![document];
        self.transport
            .request_data(Method::POST, &path, Operation::Write, Some(&body))
            .await
    }

    /// Batch inserts multiple documents into an index.
    ///
    /// `POST /index/{index_name}/documents`
    ///
    /// # Errors
    ///
    /// Returns [`Error::Configuration`](crate::Error::Configuration) if no
    /// ingest key is configured, [`Error::NotFound`](crate::Error::NotFound)
    /// if the index does not exist, or
    /// [`Error::Validation`](crate::Error::Validation) if any document does not
    /// match the index schema.
    pub async fn batch_insert_documents(
        &self,
        index_name: &str,
        documents: &[serde_json::Value],
    ) -> error::Result<String> {
        let path = format!("index/{index_name}/documents");
        self.transport
            .request_data(Method::POST, &path, Operation::Write, Some(&documents))
            .await
    }

    /// Deletes the documents whose own `id` field matches `document_id`.
    ///
    /// Sends `DELETE /index/{index_name}/documents/query` with an `exact`
    /// query on `id`. The id is escaped with [`escape`], so whitespace or
    /// query syntax in it cannot widen the delete.
    ///
    /// On a `text` id field (the usual case) the match is by words, not the
    /// whole id: the field's tokenizer splits ids at spaces and punctuation
    /// and lower-cases them, and the query matches every document whose id
    /// contains the given id's words in order. So `"1"` also removes `SKU-1`,
    /// and `"OR"` also removes `Or-1`. To delete one particular document, use
    /// [`delete_document_by_internal_id`](Self::delete_document_by_internal_id).
    ///
    /// The engine deletes only the first `limit` matches of a query (20 when
    /// omitted), so `limit` is set to 10,000 to cover a document inserted more
    /// than once under the same id. One call therefore removes at most 10,000 documents: if `num_removed`
    /// is 10,000, more copies may remain, so commit and call again. Deleting
    /// an id that does not exist succeeds with a `num_removed` of zero.
    ///
    /// Write numeric ids as their decimal digits (`"42"`). The deletion takes
    /// effect once the transaction is committed.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Configuration`](crate::Error::Configuration) if no
    /// ingest key is configured, or
    /// [`Error::Validation`](crate::Error::Validation) if the index does not
    /// exist (the engine answers 400).
    pub async fn delete_document(
        &self,
        index_name: &str,
        document_id: &str,
    ) -> error::Result<DocumentDeleteResponse> {
        let path = format!("index/{index_name}/documents/query");
        let body = DeleteByQueryBody {
            query: QueryPayload::Single(SearchQuery::exact(id_clause(document_id))),
            limit: DELETE_BY_ID_LIMIT,
        };
        self.transport
            .request_data(Method::DELETE, &path, Operation::Write, Some(&body))
            .await
    }

    /// Deletes the documents whose own `id` field matches any of
    /// `document_ids`.
    ///
    /// Sends `DELETE /index/{index_name}/documents/query` with one `should`
    /// `exact` clause on `id` per distinct id, each escaped as in
    /// [`delete_document`](Self::delete_document), and a `limit` of 10,000.
    /// Ids may be strings or numbers (a `serde_json::Value` list can mix them);
    /// numbers are written as their decimal digits, and a repeated id is sent
    /// once (`3` and `"3"` are the same id). On a `text` id field each id
    /// matches by words, not the whole id, as described for
    /// [`delete_document`](Self::delete_document): `"1"` also removes `SKU-1`.
    ///
    /// More than 1,000 distinct ids are sent as several requests of at most
    /// 1,000 ids each. Each request removes at most 10,000 documents, counting
    /// every copy of every id in it. The result adds up `num_removed` across
    /// the requests and carries the last request's `detail`, so:
    ///
    /// - a `num_removed` of 10,000 or more means one request may have reached
    ///   the limit and more copies may remain: commit and call again. A check
    ///   for exactly 10,000 misses a capped request followed by others;
    /// - a document matched by two different ids in different requests is
    ///   counted twice.
    ///
    /// If a request fails, the ones before it have already been applied.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Configuration`](crate::Error::Configuration) if no
    /// ingest key is configured, or
    /// [`Error::Validation`](crate::Error::Validation) either before anything
    /// is sent, when `document_ids` is empty or an id is not a string, number
    /// or boolean, or from the engine (400), when the index does not exist.
    pub async fn batch_delete_documents(
        &self,
        index_name: &str,
        document_ids: &[impl Serialize],
    ) -> error::Result<DocumentDeleteResponse> {
        // An empty list would send an empty clause list, which the engine
        // does not read as "nothing" (VAL-020).
        if document_ids.is_empty() {
            return Err(error::Error::Validation {
                message: "document_ids must not be empty".into(),
                field: Some("document_ids".into()),
            });
        }

        let path = format!("index/{index_name}/documents/query");
        // Until a commit, a later request counts a document an earlier one
        // already deleted, so a repeated id is sent once (OPS-021).
        let mut seen = HashSet::new();
        let mut clauses = Vec::new();
        for id in document_ids {
            let clause = id_clause(&id_text(id)?);
            if seen.insert(clause.clone()) {
                clauses.push(SearchQuery::exact(clause).with_occur(OccurMode::Should));
            }
        }

        let mut total = DocumentDeleteResponse {
            detail: String::new(),
            num_removed: 0,
        };
        for batch in clauses.chunks(MAX_IDS_PER_DELETE) {
            let body = DeleteByQueryBody {
                query: QueryPayload::Multiple(batch.to_vec()),
                limit: DELETE_BY_ID_LIMIT,
            };
            let response: DocumentDeleteResponse = self
                .transport
                .request_data(Method::DELETE, &path, Operation::Write, Some(&body))
                .await?;
            total.num_removed += response.num_removed;
            total.detail = response.detail;
        }
        Ok(total)
    }

    /// Deletes a document by Searchcraft's internal ID.
    ///
    /// The internal ID is the `document_id` on a [`SearchHit`], as opposed to
    /// [`delete_document`](Self::delete_document), which matches on your own
    /// `id` field.
    ///
    /// `DELETE /index/{index_name}/documents/{internal_id}`
    ///
    /// # Errors
    ///
    /// Returns [`Error::Configuration`](crate::Error::Configuration) if no
    /// ingest key is configured, or
    /// [`Error::NotFound`](crate::Error::NotFound) if the index does not exist.
    pub async fn delete_document_by_internal_id(
        &self,
        index_name: &str,
        internal_id: &str,
    ) -> error::Result<DocumentDeleteDetail> {
        let path = format!("index/{index_name}/documents/{internal_id}");
        self.transport
            .request_data(Method::DELETE, &path, Operation::Write, None::<&()>)
            .await
    }

    /// Deletes every document in an index, leaving the index itself in place.
    ///
    /// `DELETE /index/{index_name}/documents/all`
    ///
    /// # Errors
    ///
    /// Returns [`Error::Configuration`](crate::Error::Configuration) if no
    /// ingest key is configured, or
    /// [`Error::NotFound`](crate::Error::NotFound) if the index does not exist.
    pub async fn delete_all_documents(&self, index_name: &str) -> error::Result<String> {
        let path = format!("index/{index_name}/documents/all");
        self.transport
            .request_data(Method::DELETE, &path, Operation::Write, None::<&()>)
            .await
    }

    /// Gets a document by its internal Searchcraft ID.
    ///
    /// The internal ID is the `document_id` on a [`SearchHit`], which is
    /// distinct from your own `id` field.
    ///
    /// `GET /index/{index_name}/documents/{internal_id}`
    ///
    /// # Errors
    ///
    /// Returns [`Error::Configuration`](crate::Error::Configuration) if no read
    /// key is configured, [`Error::NotFound`](crate::Error::NotFound) if the
    /// index or document does not exist, or
    /// [`Error::Http`](crate::Error::Http) if the document does not deserialize
    /// into `T`.
    pub async fn get_document<T: serde::de::DeserializeOwned>(
        &self,
        index_name: &str,
        internal_id: &str,
    ) -> error::Result<SearchHit<T>> {
        let path = format!("index/{index_name}/documents/{internal_id}");
        self.transport
            .request_data(Method::GET, &path, Operation::Read, None::<&()>)
            .await
    }
}
