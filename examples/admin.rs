//! Admin example — demonstrates index and document management.
//!
//! # Usage
//!
//! ```sh
//! export SEARCHCRAFT_URL="https://my-instance.searchcraft.io"
//! export SEARCHCRAFT_READ_KEY="sc-read-..."
//! export SEARCHCRAFT_INGEST_KEY="sc-ingest-..."
//! export SEARCHCRAFT_ADMIN_KEY="sc-super-user-..."   # creating an index needs a super-user key
//! cargo run --example admin
//! ```

use searchcraft::admin::types::IndexConfig;
use searchcraft::{Config, SearchcraftClient};

/// Reads a required environment variable, as a configuration error if unset.
fn env(name: &str) -> Result<String, searchcraft::Error> {
    std::env::var(name).map_err(|_| searchcraft::Error::Configuration(format!("set {name}")))
}

#[tokio::main]
async fn main() -> Result<(), searchcraft::Error> {
    let url = env("SEARCHCRAFT_URL")?;
    let read_key = env("SEARCHCRAFT_READ_KEY")?;
    let ingest_key = env("SEARCHCRAFT_INGEST_KEY")?;
    let admin_key = env("SEARCHCRAFT_ADMIN_KEY")?;

    let config = Config::new(&url, Some(&read_key), Some(&ingest_key))?.with_admin_key(admin_key);
    let client = SearchcraftClient::from_config(config)?;

    // --- List indices ---
    println!("=== Listing indices ===");
    let indices = client.list_indices().await?;
    for name in &indices.index_names {
        println!("  - {name}");
    }

    // --- Create an index ---
    let index_name = "example-products";
    println!("\n=== Creating index \"{index_name}\" ===");
    let config = IndexConfig::default();
    match client.create_index(index_name, &config).await {
        Ok(msg) => println!("  Created: {msg}"),
        Err(e) => println!("  Skipped (may already exist): {e}"),
    }

    // --- Insert documents ---
    println!("\n=== Inserting documents ===");
    let docs = vec![
        serde_json::json!({
            "id": "prod-1",
            "title": "Gaming Laptop",
            "category": "electronics",
            "price": 1299.99
        }),
        serde_json::json!({
            "id": "prod-2",
            "title": "Wireless Mouse",
            "category": "electronics",
            "price": 29.99
        }),
    ];
    client.batch_insert_documents(index_name, &docs).await?;
    println!("  Inserted {} documents", docs.len());

    // --- Get index stats ---
    println!("\n=== Index stats ===");
    let stats = client.get_index_stats(index_name).await?;
    println!("  Document count: {}", stats.document_count);

    // --- Health check ---
    println!("\n=== Health check ===");
    let health = client.health_check().await?;
    println!("  Status: {} — {}", health.status, health.data);

    Ok(())
}
