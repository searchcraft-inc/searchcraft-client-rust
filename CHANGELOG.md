# Changelog

## Unreleased

### Added

- `AuthKeyPermission::AI` (`LLM_RAG_SUMMARIES`, mask `64`) and
  `AuthKeyPermission::ANALYTICS` (`READ_ANALYTICS`, mask `256`). These are
  add-ons, combined with a level using `|`, e.g.
  `AuthKeyPermission::READ | AuthKeyPermission::AI` for a public key that can
  request AI summaries.
- `AuthKeyPermission` can be combined with raw `permissions` bits
  (`AuthKeyPermission::READ | permissions::READ_ANALYTICS`), and supports `|=`
  with either form.
- `search_federation_summary`, which streams an AI summary of a federation's
  results (`POST /federation/{federation}/search/summary`) as the same stream
  type as `search_summary`, and `get_federation_capabilities`
  (`GET /federation/{federation}/capabilities`), returning
  `FederationCapabilities`, the index capabilities shape. Both use the read
  key, which must be a federation read key; the summary also needs the AI
  add-on (engine 0.12.0, OPS-012, OPS-033, OPS-041).
- Engine 0.12.0 search features (OPS-010, OPS-011, QRY-010):
  `SearchQuery::semantic`, `QueryBuilder::semantic()` and
  `QueryMode::Semantic` for `semantic` clauses (natural language; the read key
  needs the AI add-on); `SearchRequest::facets` and
  `SearchRequest::facet_depth`; and `SearchResponseData::semantic`, a
  `SemanticInfo` with `original_query`, `detected_intent`, `bm25_keywords` and
  `intent_cached`, present when the request had a semantic clause.
- `AiCapabilities::semantic_search_configured` and
  `AiCapabilities::intent_detection_model_configured` (`false` when an older
  engine does not report them), and `AiConfig::intent_detection_model`
  (OPS-032, OPS-033).
- `Federation` and `FederationRequest` gain the federation's own `ai_enabled`
  and `ai` (engine 0.12.0), omitted when unset. `update_federation` keeps the
  stored values when they are left unset (OPS-040).
- `search::query::escape`, which backslash-escapes the characters the query
  language reserves so a value from user input matches literally (QRY-020):
  the ones the Search page lists; `<`, `>` and `'`, since the engine reads
  `id:>10` as a range and `'` as the start of a phrase; every Unicode
  whitespace character, since any of them ends a term (`id:a<tab>b` matches
  the id `a`); a `-` at the start of the value, which is otherwise a 400;
  and the first character of a value that is exactly `AND`, `OR`, `NOT` or
  `IN`, or that starts and ends with `/`, both otherwise a 400. Facet paths
  such as `/fiction/sci` are unchanged.
  The `term`, `field` and `field_in` builder steps point to it; they still
  insert values as given.

### Changed

- The client targets Searchcraft engine **0.12.0** (was 0.11.0).
- **Breaking:** key slots follow what engine 0.12.0 requires for each route
  (KEY-010). A call whose slot is empty returns `Error::Configuration` without
  sending anything; there is no fallback to another key (KEY-002, KEY-003).
  - `create_index` and `create_index_overwriting` use the admin key, which
    must be a super-user key (`AuthKeyPermission::SUPER_USER`); `delete_index`
    uses the admin key. Both used the ingest key, which the engine rejects.
  - `replace_index` and `update_index` use the ingest key, or the admin key
    when the config sets `ai` or `ai_enabled` (to any value), since only a key
    holding `MODIFY_INDEX` may change AI settings (KEY-011). Before, AI changes
    went with the ingest key, so the engine ignored them on a replace and
    rejected them on an update.
  - `list_federations_by_organization` uses the ingest key (the engine
    requires write permissions for it) instead of the read key.
  - `update_federation` and `delete_federation` use the admin key instead of
    the ingest key.
  - `track_measure_event` and `track_measure_batch` use the read key instead
    of the ingest key, so browser code holding a public key can record events.
  - `health_check` and `get_measure_status` are public: they send the read key
    when configured and no `Authorization` header otherwise, instead of
    failing when no read key is configured.
- **Breaking:** new public fields on `SearchRequest` (`facets`,
  `facet_depth`), `SearchQuery` (`semantic`), `SearchResponseData`
  (`semantic`), `AiCapabilities` (two flags), `AiConfig`
  (`intent_detection_model`) and `Federation` and `FederationRequest` (`ai`,
  `ai_enabled`), and the `QueryMode::Semantic` variant. Code that builds these
  types with a struct literal must set the new fields (`None` or `false`), or
  use the constructors and `..Default::default()` where available.
- **Breaking:** `QueryMode` is `#[non_exhaustive]`, so a `match` on it needs a
  wildcard arm; modes the engine adds later will not break it again.
- **Breaking:** a custom `Authorization` header (`Config::with_header`, in
  any case) makes building the client fail with `Error::Configuration`
  (CFG-004). The client sends the key each call needs; a custom value was
  also sent on `health_check` and `get_measure_status` when no read key is
  configured.

### Removed

- **Breaking:** the `fieldnorms` and `precision` fields are removed from
  `FieldConfig`. Both are engine internals that are not part of the documented
  Searchcraft API, so the client no longer exposes them. Omitting them leaves
  the engine's defaults in place, and existing indexes are unaffected. Configs
  that still contain these keys continue to deserialize.

### Fixed

- `get_synonyms`, `get_stopwords` and `get_default_stopwords` now send the
  ingest key instead of the read key. The engine requires synonym, stopword or
  document permissions for these reads, so a search-only read key always got a
  401. A client configured without an ingest key now gets
  `Error::Configuration` from them.
- `delete_document` escapes the id (`a b:(c)` is sent as `id:a\ b\:\(c\)`)
  and sends `limit: 10000`. Before, an id with a space or query syntax could
  delete other documents, and only the first 20 copies of a repeated id were
  removed (OPS-021).
- `batch_delete_documents` now deletes by query, with one escaped `should`
  clause per distinct id (`3` and `"3"` count as one), `limit: 10000`, and at
  most 1,000 ids per request (more are split across requests and their
  `num_removed` added up). It used the field-match route, which compares the
  raw value with the indexed terms, so on an ordinary text `id` field ids
  such as `SKU-1` matched nothing and the call reported `num_removed: 0`
  (OPS-021). Ids must be strings, numbers or booleans; anything else is a
  `Validation` error before sending. Its docs say that a summed
  `num_removed` of 10,000 or more means one request may have reached the
  limit.
- **Breaking:** `batch_delete_documents` with an empty list is a `Validation`
  error and sends nothing (VAL-020).
- **Breaking:** `get_federation_stats` failed to decode every engine
  response. `FederationStats` is now the engine's shape, the same as
  `AllIndexStatsResponse` (`index_count`, `total_document_count`, and
  `indices` as one `{ name: { document_count } }` object per index), and
  `FederationIndexStats` is removed (OPS-040).
- **Breaking:** `delete_document_by_internal_id` failed to decode every engine
  response. It now returns `DocumentDeleteDetail { detail }` instead of
  `String` (OPS-023).

### Documentation

- `delete_document` and `batch_delete_documents` say that on a `text` id field
  the delete matches by words, not the whole id: the tokenizer splits ids at
  spaces and punctuation and lower-cases them, so deleting `1` also removes
  `SKU-1` (observed on engine 0.12.0). They point to
  `delete_document_by_internal_id` for deleting one particular document
  (OPS-021).
- `IndexConfig::auto_commit_delay` is documented in seconds, which is how the
  engine reads it, not milliseconds. The README's `Some(5000)` example, which
  set an 83-minute delay, is now `Some(5)`.
- README examples for committing writes, reading and deleting documents,
  synonyms and stopwords, and creating and revoking auth keys.

## 0.1.0

Initial release. An async Rust client for the Searchcraft API, targeting
Searchcraft engine **0.11.0**.

The client covers the full API surface — search and federated search, index and
document management, federations, authentication keys, synonyms and stopwords,
transactions, and analytics — with typed requests and responses throughout.

- **Search.** A composable, immutable query builder covering every query kind
  the engine supports, with boolean composition, field-scoped matching, range
  and comparison filters, facets, sorting, and pagination.

- **Streaming AI summaries.** LLM-generated summaries of a result set arrive as
  they are produced, decoded from Server-Sent Events into a typed stream.
  Malformed frames and dropped connections surface as error events rather than
  ending the stream, and the request timeout bounds only connection setup so a
  slow generation is never cut short.

- **Management.** Index, document, federation, auth key, synonym, stopword, and
  transaction operations, each sending the appropriate one of the read, ingest,
  and admin keys you configure.

- **Analytics.** Event and batch tracking, plus the dashboard reports with the
  full set of filters the engine accepts.

- **Errors you can act on.** A typed error enum separating configuration
  mistakes from authentication, not-found, validation, API, and network
  failures, with helpers for the HTTP status and whether a retry is worth
  attempting.

- **Built to age well.** Values the engine adds later — new LLM providers,
  new permission bits — round-trip instead of failing to deserialize, so a
  newer engine release does not break an older client.

- **Configurable transport.** Built on [`reqwest`](https://docs.rs/reqwest)
  with `rustls` by default and an optional `native-tls` backend, plus
  configurable timeouts and custom headers. API keys are held in
  [`secrecy`](https://docs.rs/secrecy) wrappers so they are not logged by
  accident.
