<img alt="Searchcraft" src="https://raw.githubusercontent.com/searchcraft-inc/searchcraft-client-rust/main/header.png">

<h1 align="center">Searchcraft Rust Client</h1>

<p align="center">
An async Rust client library for the <a href="https://searchcraft.io">Searchcraft</a> API.
</p>

<p align="center">
  <a href="https://docs.searchcraft.io"><strong>Documentation</strong></a> ·
  <a href="https://searchcraft.io"><strong>Website</strong></a> ·
  <a href="https://github.com/searchcraft-inc/searchcraft-issues/issues"><strong>Issues</strong></a>
</p>

<p align="center">
  <a href="https://crates.io/crates/searchcraft">
    <img src="https://img.shields.io/crates/v/searchcraft.svg?logo=rust&style=flat" alt="Crates.io">
  </a>
  <a href="https://docs.rs/searchcraft">
    <img src="https://docs.rs/searchcraft/badge.svg" alt="docs.rs">
  </a>
  <a href="https://www.rust-lang.org/">
    <img src="https://img.shields.io/badge/Rust-1.75+-orange.svg?logo=rust&style=flat" alt="Rust">
  </a>
  <a href="https://github.com/searchcraft-inc/searchcraft-client-rust/blob/main/LICENSE">
    <img src="https://img.shields.io/badge/License-Apache_2.0-blue.svg?style=flat" alt="License">
  </a>
</p>

---

## Features

- Fully typed, async API built on [`reqwest`](https://docs.rs/reqwest).
- Composable, immutable query builder.
- Support for all Searchcraft query kinds (fuzzy, exact, dynamic, semantic,
  term, more-like-this).
- Full index, document, federation, synonym, and stopword management.
- Streaming AI search summaries over Server-Sent Events.
- Analytics via the Measure API, including the dashboard reports.
- `rustls` by default, with an optional `native-tls` backend.
- API keys held in [`secrecy`](https://docs.rs/secrecy) wrappers so they are not
  logged by accident.

## Installation

Add the crate to your project:

```sh
cargo add searchcraft
```

Or add it manually to your `Cargo.toml`:

```toml
[dependencies]
searchcraft = "0.1"
```

## Quick start

```rust,no_run
use searchcraft::SearchcraftClient;
use searchcraft::search::query::QueryBuilder;

#[tokio::main]
async fn main() -> Result<(), searchcraft::Error> {
    let client = SearchcraftClient::new(
        "https://my-instance.searchcraft.io",
        Some("sc-read-key"),
        None::<String>,
    )?;

    let request = QueryBuilder::fuzzy()
        .term("laptop")
        .limit(10)
        .build_request();

    let response = client
        .search_index::<serde_json::Value>("products", &request)
        .await?;

    for hit in &response.data.hits {
        // `score` is None when results are ordered by a field rather than
        // by relevance.
        match hit.score {
            Some(score) => println!("{} (score: {score:.2})", hit.document_id),
            None => println!("{}", hit.document_id),
        }
    }

    Ok(())
}
```

## Feature flags

| Feature      | Default | Description                   |
|--------------|---------|-------------------------------|
| `rustls`     | ✅      | Use rustls for TLS            |
| `native-tls` | ❌      | Use the platform's native TLS |

To use native TLS instead of rustls:

```toml
[dependencies]
searchcraft = { version = "0.1", default-features = false, features = ["native-tls"] }
```

## API overview

### Search

Search a single index or a federation of indices:

```rust,no_run
# async fn example() -> Result<(), searchcraft::Error> {
# let client = searchcraft::SearchcraftClient::new("https://x.io", Some("k"), None::<String>)?;
use searchcraft::search::query::QueryBuilder;

// Fuzzy search with boolean composition
let request = QueryBuilder::fuzzy()
    .term("laptop")
    .and("gaming")
    .not("refurbished")
    .limit(20)
    .build_request();

let results = client.search_index::<serde_json::Value>("products", &request).await?;

// Federation search
let results = client.search_federation::<serde_json::Value>("global", &request).await?;
# Ok(())
# }
```

The `QueryBuilder` supports fuzzy, exact, dynamic and semantic query modes, field
queries, range queries, comparisons, boolean composition (`and`/`or`/`not`),
grouping, pagination (`limit`/`offset`), and sorting (`order_by`). The engine
reduces a `limit` above its configured maximum rather than rejecting it.

Builder steps insert values as given, so query syntax in them takes effect. Run
text from user input through `searchcraft::search::query::escape` first:

```rust
use searchcraft::search::query::{escape, QueryBuilder};

let user_input = "C++ (2nd ed.)";
let request = QueryBuilder::exact()
    .field("title", escape(user_input))
    .build_request();
```

Options the builder does not set can be set on the request it returns. On
engine 0.12.0+, `facets: Some(false)` skips facet counting and `facet_depth:
Some(1)` returns top-level facet counts without children:

```rust
use searchcraft::search::query::QueryBuilder;

let mut request = QueryBuilder::fuzzy().term("dragon").build_request();
request.facet_depth = Some(1);
```

### Semantic search

Engine 0.12.0+ can search by meaning: a `semantic` clause carries natural
language, which the engine turns into keyword searches with the index's intent
detection model. It needs a read key with the AI add-on
(`AuthKeyPermission::READ | AuthKeyPermission::AI`; a plain read key gets
`Error::Authentication`), and `ai_enabled` plus an `ai.intent_detection_model`
on the index (`get_index_capabilities` reports it as
`ai.semantic_search_configured`). The response carries a `semantic` block
describing what the engine did:

```rust,no_run
# async fn example() -> Result<(), searchcraft::Error> {
# let client = searchcraft::SearchcraftClient::new("https://x.io", Some("k"), None::<String>)?;
use searchcraft::search::query::QueryBuilder;

let request = QueryBuilder::semantic()
    .term("movies about a man who loses his memory")
    .limit(10)
    .build_request();

let response = client.search_index::<serde_json::Value>("movies", &request).await?;
if let Some(semantic) = &response.data.semantic {
    println!("intent: {}", semantic.detected_intent);
    println!("keywords: {:?}", semantic.bm25_keywords);
}
# Ok(())
# }
```

A request may hold one semantic clause, combined with other clauses (it cannot
be `mustnot`). Summaries reject it. If the LLM provider fails, the engine
answers 502 (`Error::Api`, retryable) rather than falling back to a keyword
search.

### AI search summaries

Engine 0.10.0+ can stream an LLM-generated summary of a query's results over
Server-Sent Events. Check [`get_index_capabilities`] first — the endpoint
requires AI features to be enabled on the index and a read key with the AI
add-on (`AuthKeyPermission::READ | AuthKeyPermission::AI`); a plain read key
gets `Error::Authentication`:

```rust,no_run
# async fn example() -> Result<(), searchcraft::Error> {
# let client = searchcraft::SearchcraftClient::new("https://x.io", Some("k"), None::<String>)?;
use searchcraft::search::query::QueryBuilder;
use searchcraft::search::types::SummaryStreamEvent;
use searchcraft::search::StreamExt;

let capabilities = client.get_index_capabilities("products").await?;
if capabilities.ai.enabled {
    let request = QueryBuilder::fuzzy().term("laptop").build_request();
    let mut stream = client.search_summary("products", &request).await?;

    while let Some(event) = stream.next().await {
        match event {
            SummaryStreamEvent::Delta(d) => print!("{}", d.content),
            SummaryStreamEvent::Done(d) => println!("\n({} results)", d.results_count),
            SummaryStreamEvent::Error(e) => eprintln!("summary failed: {}", e.message),
            SummaryStreamEvent::Metadata(_) => {}
        }
    }
}
# Ok(())
# }
```

Malformed frames and mid-stream transport failures arrive as `Error` events
rather than ending the stream. A stream that ends with neither a `Done` nor an
`Error` event was cut short, so treat its summary as incomplete. The configured timeout bounds only connection
setup for this endpoint, so a slow generation is never cut short. Summary
requests always send `Accept: text/event-stream`, even if you configure another
`Accept` header.

On engine 0.12.0+, `search_federation_summary` summarizes a federation's
results and returns the same stream. It needs a read key created for that
federation that also carries the AI add-on, and AI settings (`ai_enabled` and
`ai.search_summary`) on the federation itself; its member indices' settings are
not used. `get_federation_capabilities` reports what the federation has
configured:

```rust,no_run
# async fn example() -> Result<(), searchcraft::Error> {
# let client = searchcraft::SearchcraftClient::new("https://x.io", Some("k"), None::<String>)?;
use searchcraft::search::query::QueryBuilder;
use searchcraft::search::types::SummaryStreamEvent;
use searchcraft::search::StreamExt;

if client.get_federation_capabilities("news").await?.ai.search_summary_configured {
    let request = QueryBuilder::fuzzy().term("election results").build_request();
    let mut stream = client.search_federation_summary("news", &request).await?;
    let mut finished = false;
    while let Some(event) = stream.next().await {
        match event {
            SummaryStreamEvent::Delta(d) => print!("{}", d.content),
            SummaryStreamEvent::Done(_) => finished = true,
            SummaryStreamEvent::Error(e) => {
                eprintln!("summary failed: {}", e.message);
                finished = true;
            }
            SummaryStreamEvent::Metadata(_) => {}
        }
    }
    if !finished {
        eprintln!("summary incomplete: the stream ended early");
    }
}
# Ok(())
# }
```

[`get_index_capabilities`]: https://docs.rs/searchcraft/latest/searchcraft/struct.SearchcraftClient.html#method.get_index_capabilities

### Cancelling requests

Every method returns an ordinary future, and `search_summary` an ordinary
stream, so cancellation needs no extra API. Dropping the future or stream
before it finishes aborts the request and closes its connection. The examples
below use Tokio.

To stop a summary early, drop the stream:

```rust,no_run
# async fn example() -> Result<(), searchcraft::Error> {
# let client = searchcraft::SearchcraftClient::new("https://x.io", Some("k"), None::<String>)?;
# let request = searchcraft::search::query::QueryBuilder::fuzzy().term("x").build_request();
use searchcraft::search::types::SummaryStreamEvent;
use searchcraft::search::StreamExt;

let mut stream = client.search_summary("products", &request).await?;
let mut summary = String::new();

while let Some(event) = stream.next().await {
    if let SummaryStreamEvent::Delta(d) = event {
        summary.push_str(&d.content);
        if summary.len() >= 500 {
            break;
        }
    }
}
// `break` alone leaves the connection open until `stream` goes out of scope.
drop(stream);
# Ok(())
# }
```

To give one call a deadline shorter than the configured timeout, wrap it in
`tokio::time::timeout`. When the deadline passes, the request is dropped and
you get `Elapsed` back. The configured timeout still applies on its own and
reports `Error::Network`, so you can tell the two apart:

```rust,no_run
# async fn example() -> Result<(), searchcraft::Error> {
# let client = searchcraft::SearchcraftClient::new("https://x.io", Some("k"), None::<String>)?;
# let request = searchcraft::search::query::QueryBuilder::fuzzy().term("x").build_request();
use std::time::Duration;

let search = client.search_index::<serde_json::Value>("products", &request);
match tokio::time::timeout(Duration::from_millis(300), search).await {
    Ok(result) => println!("Found {} results", result?.data.count),
    Err(_elapsed) => println!("Search took too long; cancelled"),
}
# Ok(())
# }
```

For search-as-you-type, race each search against the next query with
`tokio::select!`. If a newer query wins, the stale search is dropped, so a slow
response to an old query can't overwrite the results of a new one:

```rust,no_run
# async fn example(
#     client: searchcraft::SearchcraftClient,
#     mut queries: tokio::sync::mpsc::Receiver<String>,
# ) -> Result<(), searchcraft::Error> {
# fn render<T>(_: T) {}
use searchcraft::search::query::QueryBuilder;

// `queries` receives the search box contents on each keystroke.
let mut next = queries.recv().await;
while let Some(text) = next {
    let request = QueryBuilder::fuzzy().term(text).limit(10).build_request();
    tokio::select! {
        result = client.search_index::<serde_json::Value>("products", &request) => {
            render(result?);
            next = queries.recv().await;
        }
        newer = queries.recv() => next = newer,
    }
}
# Ok(())
# }
```

Cancelling stops the client from waiting. The server may still finish work it
has already started.

### Index management

Creating an index uses the admin key, which must be a super-user key; reads use
the read key, and updates without AI settings use the ingest key (see
[Which key each call uses](#which-key-each-call-uses)).

```rust,no_run
# async fn example() -> Result<(), searchcraft::Error> {
# let config = searchcraft::Config::new("https://x.io", Some("k"), Some("w"))?
#     .with_admin_key("super-user-key");
# let client = searchcraft::SearchcraftClient::from_config(config)?;
use std::collections::HashMap;
use searchcraft::admin::types::{FieldConfig, FieldType, IndexConfig};

// List indices
let indices = client.list_indices().await?;

// Create an index. Request types have `Default` or a `new` constructor, so you
// only spell out the fields you care about.
let config = IndexConfig {
    language: Some("en".into()),
    search_fields: Some(vec!["title".into()]),
    fields: Some(HashMap::from([(
        "title".to_string(),
        FieldConfig {
            stored: Some(true),
            required: Some(true),
            ..FieldConfig::new(FieldType::Text)
        },
    )])),
    ..Default::default()
};
client.create_index("my-index", &config).await?;

// Update sends only the fields you set, leaving the rest untouched.
// `auto_commit_delay` is in seconds.
let patch = IndexConfig { auto_commit_delay: Some(5), ..Default::default() };
client.update_index("my-index", &patch).await?;

// Get index stats
let stats = client.get_index_stats("my-index").await?;
println!("Documents: {}", stats.document_count);
# Ok(())
# }
```

### Document ingestion

Document writes use the ingest key. The engine buffers writes and deletes
until they are committed. With `auto_commit_delay` above `0`, the buffer is
committed once that many seconds pass with no further writes. With `0`,
nothing is committed until you call `commit_transaction`.

```rust,no_run
# async fn example() -> Result<(), searchcraft::Error> {
# let client = searchcraft::SearchcraftClient::new("https://x.io", Some("k"), Some("w"))?;
let doc = serde_json::json!({
    "id": "doc-1",
    "title": "Gaming Laptop",
    "price": 999.99
});

client.insert_document("products", &doc).await?;

// Batch insert
let docs = vec![doc];
client.batch_insert_documents("products", &docs).await?;

// Commit now rather than waiting for the auto-commit timer. Searches pick up
// a commit shortly after it returns, not instantly. `rollback_transaction`
// discards everything since the last commit instead.
client.commit_transaction("products").await?;
# Ok(())
# }
```

### Reading and deleting documents

`get_document` takes Searchcraft's internal ID, the `document_id` on a search
hit, not your own `id` field. The delete methods take your `id` values.
Deleting an ID that does not exist succeeds with `num_removed` of `0`.

```rust,no_run
# async fn example() -> Result<(), searchcraft::Error> {
# let client = searchcraft::SearchcraftClient::new("https://x.io", Some("k"), Some("w"))?;
use searchcraft::search::query::QueryBuilder;

let request = QueryBuilder::exact().field("id", "doc-1").build_request();
let results = client.search_index::<serde_json::Value>("products", &request).await?;
if let Some(hit) = results.data.hits.first() {
    let fetched = client
        .get_document::<serde_json::Value>("products", &hit.document_id)
        .await?;
    println!("{}", fetched.doc["title"]);
}

// Delete one document, or several, by your `id` field. Each id is escaped
// for you, so whitespace or query syntax in it cannot widen the delete. On a
// `text` id field the match is by words: "1" would also delete "SKU-1". To
// delete one particular document, use delete_document_by_internal_id.
let deleted = client.delete_document("products", "doc-1").await?;
println!("Removed {}", deleted.num_removed);
client.batch_delete_documents("products", &["doc-2", "doc-3"]).await?;

// Remove every document, keeping the index and its schema
client.delete_all_documents("products").await?;

// Deletes are buffered like writes
client.commit_transaction("products").await?;
# Ok(())
# }
```

### Synonyms and stopwords

Every synonym and stopword call uses the ingest key, reads included, because
the engine refuses them to a search-only key. Each synonym entry has the form `"synonym:original-term"`, and either side
can list several comma-separated terms with no spaces. Synonyms apply only to
fuzzy queries.

```rust,no_run
# async fn example() -> Result<(), searchcraft::Error> {
# let client = searchcraft::SearchcraftClient::new("https://x.io", Some("k"), Some("w"))?;
// A fuzzy search for "nyc" or "ny" now also matches "new york"
client.add_synonyms("products", &["nyc,ny:new york", "notebook:laptop"]).await?;

// Returns a map from each synonym to the terms it matches
let synonyms = client.get_synonyms("products").await?;
println!("{:?}", synonyms.get("nyc"));

// Delete by synonym, not by the full entry
client.delete_synonyms("products", &["notebook"]).await?;
# Ok(())
# }
```

Stopwords are stripped only from indexes with `exclude_stop_words` enabled.
Each language has a built-in list; the methods below manage your own additions
to it.

```rust,no_run
# async fn example() -> Result<(), searchcraft::Error> {
# let client = searchcraft::SearchcraftClient::new("https://x.io", Some("k"), Some("w"))?;
client.add_stopwords("products", &["acme", "inc"]).await?;

let built_in = client.get_default_stopwords("products").await?;
let current = client.get_stopwords("products").await?;
println!("{} built-in, {} in use", built_in.len(), current.len());

client.delete_stopwords("products", &["inc"]).await?;
# Ok(())
# }
```

### Auth keys

Creating and managing keys needs an admin key, set with
`Config::with_admin_key`. Keep admin and ingest keys on the server, and give
browsers read keys only.

```rust,no_run
# async fn example() -> Result<(), searchcraft::Error> {
use searchcraft::admin::types::{AuthKeyPermission, CreateAuthKeyRequest};
use searchcraft::{Config, SearchcraftClient};

// `Config::new` needs a read or ingest key even when only the admin key is used
let config = Config::new(
    "https://my-instance.searchcraft.io",
    Some("read-key"),
    None::<String>,
)?
.with_admin_key("admin-key");
let client = SearchcraftClient::from_config(config)?;

// A read key limited to one index, safe to ship in front-end code
let read = CreateAuthKeyRequest::new("storefront", AuthKeyPermission::READ, ["products"]);
let read_key = client.create_auth_key(&read).await?;
println!("read key: {}", read_key.token);

// An ingest key for a back-end importer: search plus document, synonym and
// stopword writes
let ingest = CreateAuthKeyRequest::new("importer", AuthKeyPermission::INGEST, ["products"]);
let ingest_key = client.create_auth_key(&ingest).await?;

// Add-ons combine with `|`. This read key can also request AI summaries.
let ai_read = CreateAuthKeyRequest::new(
    "storefront-ai",
    AuthKeyPermission::READ | AuthKeyPermission::AI,
    ["products"],
);
client.create_auth_key(&ai_read).await?;

// Every key that can reach an index
let keys = client.list_index_auth_keys("products").await?;
println!("{} keys", keys.len());

// Revoke a key
client.delete_auth_key(&ingest_key.token).await?;
# Ok(())
# }
```

Writes become searchable once committed, either by the index's
`auto_commit_delay` or by `commit_transaction`.

### Additional APIs

| Module         | Endpoints                                          |
|----------------|----------------------------------------------------|
| **Federations**| List (all, by organization), get, create, update, delete, indices, stats, capabilities |
| **Auth keys**  | List (all, by application/organization/federation/index), get, create, update, delete, permission check (self-hosted) |
| **Capabilities**| Per-index and per-federation AI capability reporting |
| **Health**     | Health check                                       |
| **Stopwords**  | Get, get defaults, add, remove, clear              |
| **Synonyms**   | Get, add, remove, clear                            |
| **Transactions**| Commit, rollback index transactions               |
| **Measure**    | Status, send events, dashboard summary/conversion/usage |

This crate targets Searchcraft engine **0.12.0** and covers the endpoints its
public documentation describes.

## Configuration

```rust,no_run
use std::time::Duration;
use searchcraft::Config;

let config = Config::new(
    "https://my-instance.searchcraft.io",
    Some("read-key"),
    Some("ingest-key"),
)?
.with_admin_key("admin-key")
.with_timeout(Duration::from_secs(10))
.with_header("X-Custom", "value");

let client = searchcraft::SearchcraftClient::from_config(config)?;
# Ok::<(), searchcraft::Error>(())
```

Custom headers go on every request. `Authorization` cannot be one of them:
the client sends the key each call needs, so `from_config` returns
`Error::Configuration` for it.

### Which key each call uses

The client holds up to three keys and picks one per call. It never falls back
to another key: a call whose key is not configured returns
`Error::Configuration` without sending anything.

| Key | Used for |
|-----|----------|
| read | Searches and summaries, reading indexes, documents and federations, federation capabilities and stats, measure events and dashboards |
| ingest | Inserting and deleting documents, transactions, synonyms and stopwords (reads included), creating federations, listing federations by organization, and replacing or updating an index **without** AI settings |
| admin | Creating indexes (needs a super-user key, mask `511`), deleting indexes, replacing or updating an index **with** AI settings (`ai` or `ai_enabled` set, to any value), updating and deleting federations, and managing auth keys |

`health_check` and `get_measure_status` are public: they send the read key when
one is configured and no `Authorization` header otherwise.

Some calls need more than the usual permissions of their key:

- Summaries and `semantic` queries need a read key with the AI add-on
  (`AuthKeyPermission::READ | AuthKeyPermission::AI`); a plain read key gets
  `Error::Authentication`.
- The measure dashboards need a read key with the analytics add-on
  (`AuthKeyPermission::READ | AuthKeyPermission::ANALYTICS`).
- Federation reads, searches and summaries need a read key created for that
  federation (its `federation_name`), with the AI add-on for summaries.
- Creating an index needs a super-user key (`AuthKeyPermission::SUPER_USER`) in
  the admin slot; an `ADMIN` key (mask `63`) covers every other admin call.

`replace_index` without AI settings keeps the index's stored AI settings. With
AI settings it replaces them with what you send, so send the complete `ai`
block.

## Error handling

All fallible operations return `searchcraft::error::Result<T>`. The `Error`
enum covers configuration mistakes, authentication failures (401/403),
not-found (404), validation errors (400), other API errors, and network
problems:

```rust,no_run
# async fn example() -> Result<(), searchcraft::Error> {
# let client = searchcraft::SearchcraftClient::new("https://x.io", Some("k"), None::<String>)?;
# let request = searchcraft::search::query::QueryBuilder::fuzzy().term("x").build_request();
match client.search_index::<serde_json::Value>("products", &request).await {
    Ok(response) => println!("Found {} results", response.data.count),
    Err(searchcraft::Error::NotFound(msg)) => eprintln!("Index not found: {msg}"),
    Err(searchcraft::Error::Authentication { status, .. }) => eprintln!("Auth failed ({status})"),
    Err(e) if e.is_retryable() => eprintln!("Transient error, retry: {e}"),
    Err(e) => eprintln!("Error: {e}"),
}
# Ok(())
# }
```

## Minimum supported Rust version

The MSRV is **1.75** (Rust 2021 edition).

## Contributing

Please file issues in the
[Searchcraft Issues](https://github.com/searchcraft-inc/searchcraft-issues)
repository.

Maintainers: see [PUBLISHING.md](PUBLISHING.md) for the release process.

## License

Licensed under the Apache License, Version 2.0. See [LICENSE](LICENSE) for the
full text.

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in this crate by you shall be licensed as above, without any
additional terms or conditions.
