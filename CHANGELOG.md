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
- `search::query::escape`, which backslash-escapes the characters the query
  language reserves so a value from user input matches literally (QRY-020).
  The `term`, `field` and `field_in` builder steps point to it; they still
  insert values as given.

### Removed

- **Breaking:** the `fieldnorms` and `precision` fields are removed from
  `FieldConfig`. Both are engine internals that are not part of the documented
  Searchcraft API, so the client no longer exposes them. Omitting them leaves
  the engine's defaults in place, and existing indexes are unaffected. Configs
  that still contain these keys continue to deserialize.

### Fixed

- `delete_document` escapes the id (`a b:(c)` is sent as `id:a\ b\:\(c\)`)
  and sends `limit: 10000`. Before, an id with a space or query syntax could
  delete other documents, and only the first 20 copies of a repeated id were
  removed (OPS-021).
- `batch_delete_documents` now deletes by query, with one escaped `should`
  clause per id, `limit: 10000`, and at most 1,000 ids per request (more are
  split across requests and their `num_removed` added up). It used the
  field-match route, which compares the raw value with the indexed terms, so
  on an ordinary text `id` field ids such as `SKU-1` matched nothing and the
  call reported `num_removed: 0` (OPS-021). Ids must be strings, numbers or
  booleans; anything else is a `Validation` error before sending.
- **Breaking:** `get_federation_stats` failed to decode every engine
  response. `FederationStats` is now the engine's shape, the same as
  `AllIndexStatsResponse` (`index_count`, `total_document_count`, and
  `indices` as one `{ name: { document_count } }` object per index), and
  `FederationIndexStats` is removed (OPS-040).
- **Breaking:** `delete_document_by_internal_id` failed to decode every engine
  response. It now returns `DocumentDeleteDetail { detail }` instead of
  `String` (OPS-023).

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
