//! Idiomatic Rust query builder for Searchcraft search requests.
//!
//! # Examples
//!
//! ```
//! use searchcraft::search::query::QueryBuilder;
//!
//! // Simple fuzzy search
//! let request = QueryBuilder::fuzzy()
//!     .term("laptop")
//!     .limit(10)
//!     .build_request();
//!
//! // Field query with sorting
//! let request = QueryBuilder::exact()
//!     .field("category", "electronics")
//!     .order_by("price", searchcraft::types::SortDirection::Asc)
//!     .limit(20)
//!     .build_request();
//!
//! // Boolean composition
//! let request = QueryBuilder::fuzzy()
//!     .term("laptop")
//!     .and("gaming")
//!     .not("refurbished")
//!     .build_request();
//! ```

use std::fmt::Write;

use super::types::{OccurMode, QueryMode, QueryPayload, SearchQuery, SearchRequest};
use crate::types::SortDirection;

/// Characters the query language reserves: the ones listed on the Search
/// page, plus `<`, `>` (which start a range such as `price:>10`) and `'`
/// (which quotes a phrase). Whitespace and a leading `-` are handled in
/// [`escape`].
const RESERVED: [char; 19] = [
    '+', ',', '^', '`', ':', '{', '}', '"', '[', ']', '(', ')', '~', '!', '\\', '*', '<', '>', '\'',
];

/// Values the query parser reads as operators unless escaped.
const OPERATOR_WORDS: [&str; 4] = ["AND", "OR", "NOT", "IN"];

/// Escapes a value so the engine reads it literally inside a query string.
///
/// Prefixes each character the query language reserves with a backslash:
///
/// - `+`, `,`, `^`, `` ` ``, `:`, `{`, `}`, `"`, `[`, `]`, `(`, `)`, `~`, `!`,
///   `\`, `*`, `<`, `>` and `'`. Without this, `id:>10` is a range that
///   matches every id sorting after `10`;
/// - every whitespace character ([`char::is_whitespace`], the Unicode
///   `White_Space` property), because any of them ends a term: unescaped,
///   `id:a<tab>b` matches the id `a`;
/// - a `-` at the start of the value, which would otherwise be a 400;
/// - the first character of a value that is exactly `AND`, `OR`, `NOT` or
///   `IN` (the parser's operators, in capitals), and of a value of three or
///   more characters that starts and ends with `/` (a regular expression,
///   which the engine refuses). Both would otherwise be a 400. Any other `/`
///   is left alone, so facet paths such as `/fiction/sci` still work.
///
/// Everything else, a later `-` and `.` included, is left as is: the parser
/// keeps a backslash in front of a character it does not treat as special,
/// so escaping more would change the term.
///
/// For the operator words and the `/…/` shape, the backslash stays in the
/// term, as it does for `<` and `>`; a `text` field's tokenizer drops it, so
/// the value matches as itself. On a `facet` field, a value that starts and
/// ends with `/` is an [`Error::Validation`](crate::Error::Validation) from
/// the engine either way.
///
/// The [`QueryBuilder`] steps never escape on their own, because callers pass
/// query syntax through them (`field("category", "/fiction/*")`). Run values
/// that come from user input through this function first.
///
/// ```
/// use searchcraft::search::query::{escape, QueryBuilder};
///
/// assert_eq!(escape("a b:(c)"), r"a\ b\:\(c\)");
/// assert_eq!(escape(">10 <=5 O'Brien"), r"\>10\ \<=5\ O\'Brien");
/// assert_eq!(escape("-a\tb-c"), "\\-a\\\tb-c");
/// assert_eq!(escape("OR"), r"\OR");
/// assert_eq!(escape("/sku/"), r"\/sku/");
/// assert_eq!(escape("/fiction/sci"), "/fiction/sci");
///
/// let user_input = "C++ (2nd ed.)";
/// let query = QueryBuilder::exact().field("title", escape(user_input)).build();
/// assert_eq!(
///     serde_json::to_value(&query).unwrap(),
///     serde_json::json!({ "exact": { "ctx": r"title:C\+\+\ \(2nd\ ed.\)" } })
/// );
/// ```
#[must_use]
pub fn escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 1);
    let regex_shape = value.chars().count() >= 3 && value.starts_with('/') && value.ends_with('/');
    if OPERATOR_WORDS.contains(&value) || regex_shape {
        out.push('\\');
    }
    for (at, c) in value.char_indices() {
        if RESERVED.contains(&c) || c.is_whitespace() || (at == 0 && c == '-') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// An immutable, chainable builder for constructing Searchcraft search queries.
///
/// Each method returns a new `QueryBuilder` instance, leaving the original
/// unchanged. Call [`build`](QueryBuilder::build) to produce a [`SearchQuery`]
/// or [`build_request`](QueryBuilder::build_request) for a complete
/// [`SearchRequest`].
#[derive(Debug, Clone)]
pub struct QueryBuilder {
    mode: QueryMode,
    occur: Option<OccurMode>,
    parts: Vec<String>,
    limit: Option<u32>,
    offset: Option<u32>,
    order_by_field: Option<String>,
    sort: Option<SortDirection>,
}

impl QueryBuilder {
    fn new(mode: QueryMode) -> Self {
        Self {
            mode,
            occur: None,
            parts: Vec::new(),
            limit: None,
            offset: None,
            order_by_field: None,
            sort: None,
        }
    }

    /// Create a fuzzy query builder.
    pub fn fuzzy() -> Self {
        Self::new(QueryMode::Fuzzy)
    }

    /// Create an exact query builder.
    pub fn exact() -> Self {
        Self::new(QueryMode::Exact)
    }

    /// Create a dynamic query builder.
    pub fn dynamic() -> Self {
        Self::new(QueryMode::Dynamic)
    }

    /// Create a semantic query builder (engine 0.12.0+).
    ///
    /// A semantic clause carries natural language, not query syntax, so only
    /// [`term`](Self::term) is meaningful in this mode; the builder does not
    /// stop you from adding other steps. See [`SearchQuery::semantic`] for the
    /// key and index configuration it needs.
    ///
    /// ```
    /// use searchcraft::search::query::QueryBuilder;
    ///
    /// let request = QueryBuilder::semantic()
    ///     .term("movies about a man who loses his memory")
    ///     .build_request();
    /// assert_eq!(
    ///     serde_json::to_value(&request).unwrap(),
    ///     serde_json::json!({
    ///         "query": { "semantic": { "ctx": "movies about a man who loses his memory" } }
    ///     })
    /// );
    /// ```
    pub fn semantic() -> Self {
        Self::new(QueryMode::Semantic)
    }

    /// Set the occur mode for boolean composition.
    #[must_use]
    pub fn occur(mut self, occur: OccurMode) -> Self {
        self.occur = Some(occur);
        self
    }

    /// Add a search term.
    ///
    /// The term is inserted as given, so query syntax in it takes effect. Pass
    /// text from user input through [`escape`] first.
    #[must_use]
    pub fn term(mut self, term: impl Into<String>) -> Self {
        self.parts.push(term.into());
        self
    }

    /// Add a `field:value` query.
    ///
    /// The value is inserted as given; pass values from user input through
    /// [`escape`] first.
    #[must_use]
    pub fn field(mut self, field: &str, value: impl std::fmt::Display) -> Self {
        self.parts.push(format!("{field}:{value}"));
        self
    }

    /// Add a `field:IN [v1 v2 ...]` query.
    ///
    /// The values are inserted as given; pass values from user input through
    /// [`escape`] first.
    #[must_use]
    pub fn field_in<V: std::fmt::Display>(mut self, field: &str, values: &[V]) -> Self {
        let vals: Vec<String> = values.iter().map(ToString::to_string).collect();
        self.parts.push(format!("{field}:IN [{}]", vals.join(" ")));
        self
    }

    /// Add a range query: `field:[from TO to]` (inclusive) or `field:{from TO to}` (exclusive).
    #[must_use]
    pub fn range(
        mut self,
        field: &str,
        from: impl std::fmt::Display,
        to: impl std::fmt::Display,
        inclusive: bool,
    ) -> Self {
        let (open, close) = if inclusive { ('[', ']') } else { ('{', '}') };
        self.parts
            .push(format!("{field}:{open}{from} TO {to}{close}"));
        self
    }

    /// Add a comparison query: `field:>value`, `field:<=value`, etc.
    #[must_use]
    pub fn compare(mut self, field: &str, op: CompareOp, value: impl std::fmt::Display) -> Self {
        self.parts.push(format!("{field}:{op}{value}"));
        self
    }

    /// Add an AND clause.
    #[must_use]
    pub fn and(mut self, query: impl Into<String>) -> Self {
        self.parts.push("AND".into());
        self.parts.push(query.into());
        self
    }

    /// Add an OR clause.
    #[must_use]
    pub fn or(mut self, query: impl Into<String>) -> Self {
        self.parts.push("OR".into());
        self.parts.push(query.into());
        self
    }

    /// Add a NOT (exclusion) term.
    #[must_use]
    pub fn not(mut self, term: impl std::fmt::Display) -> Self {
        self.parts.push(format!("-{term}"));
        self
    }

    /// Wrap a sub-query in parentheses for grouping.
    #[must_use]
    pub fn group(mut self, query: impl Into<String>) -> Self {
        self.parts.push(format!("({})", query.into()));
        self
    }

    /// Set the maximum number of results.
    #[must_use]
    pub fn limit(mut self, limit: u32) -> Self {
        self.limit = Some(limit);
        self
    }

    /// Set the pagination offset.
    #[must_use]
    pub fn offset(mut self, offset: u32) -> Self {
        self.offset = Some(offset);
        self
    }

    /// Set the field and direction to order results by.
    #[must_use]
    pub fn order_by(mut self, field: impl Into<String>, sort: SortDirection) -> Self {
        self.order_by_field = Some(field.into());
        self.sort = Some(sort);
        self
    }

    /// Build the query string from accumulated parts.
    fn build_query_string(&self) -> String {
        self.parts.join(" ")
    }

    /// Build a [`SearchQuery`] from this builder.
    pub fn build(&self) -> SearchQuery {
        let ctx = self.build_query_string();
        let mut q = match self.mode {
            QueryMode::Fuzzy => SearchQuery::fuzzy(ctx),
            QueryMode::Exact => SearchQuery::exact(ctx),
            QueryMode::Dynamic => SearchQuery::dynamic(ctx),
            QueryMode::Semantic => SearchQuery::semantic(ctx),
        };
        if let Some(occur) = self.occur {
            q = q.with_occur(occur);
        }
        q
    }

    /// Build a complete [`SearchRequest`] from this builder.
    ///
    /// Request options the builder does not cover — `time_decay_field`,
    /// `index_weighting`, `minimum_number_should_match`, `facets`,
    /// `facet_depth` — can be set on the returned value.
    #[must_use]
    pub fn build_request(&self) -> SearchRequest {
        SearchRequest {
            query: QueryPayload::Single(self.build()),
            limit: self.limit,
            offset: self.offset,
            order_by: self.order_by_field.clone(),
            sort: self.sort,
            time_decay_field: None,
            index_weighting: None,
            minimum_number_should_match: None,
            facets: None,
            facet_depth: None,
        }
    }
}

/// Comparison operators for [`QueryBuilder::compare`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompareOp {
    /// Greater than (`>`).
    Gt,
    /// Less than (`<`).
    Lt,
    /// Greater than or equal (`>=`).
    Gte,
    /// Less than or equal (`<=`).
    Lte,
}

impl std::fmt::Display for CompareOp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Gt => f.write_char('>'),
            Self::Lt => f.write_char('<'),
            Self::Gte => f.write_str(">="),
            Self::Lte => f.write_str("<="),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::types::OccurMode;

    #[test]
    fn simple_fuzzy_query() {
        let q = QueryBuilder::fuzzy().term("laptop").build();
        let json = serde_json::to_value(&q).unwrap();
        assert_eq!(json, serde_json::json!({"fuzzy": {"ctx": "laptop"}}));
    }

    #[test]
    fn field_query() {
        let q = QueryBuilder::exact()
            .field("category", "electronics")
            .build();
        let json = serde_json::to_value(&q).unwrap();
        assert_eq!(
            json,
            serde_json::json!({"exact": {"ctx": "category:electronics"}})
        );
    }

    #[test]
    fn field_in_query() {
        let q = QueryBuilder::fuzzy()
            .field_in("status", &["active", "pending"])
            .build();
        let json = serde_json::to_value(&q).unwrap();
        assert_eq!(
            json,
            serde_json::json!({"fuzzy": {"ctx": "status:IN [active pending]"}})
        );
    }

    #[test]
    fn range_query_inclusive() {
        let q = QueryBuilder::dynamic()
            .range("price", 10, 100, true)
            .build();
        let json = serde_json::to_value(&q).unwrap();
        assert_eq!(
            json,
            serde_json::json!({"dynamic": {"ctx": "price:[10 TO 100]"}})
        );
    }

    #[test]
    fn range_query_exclusive() {
        let q = QueryBuilder::dynamic()
            .range("price", 10, 100, false)
            .build();
        let json = serde_json::to_value(&q).unwrap();
        assert_eq!(
            json,
            serde_json::json!({"dynamic": {"ctx": "price:{10 TO 100}"}})
        );
    }

    #[test]
    fn compare_query() {
        let q = QueryBuilder::exact()
            .compare("price", CompareOp::Gte, 50)
            .build();
        let json = serde_json::to_value(&q).unwrap();
        assert_eq!(json, serde_json::json!({"exact": {"ctx": "price:>=50"}}));
    }

    #[test]
    fn boolean_composition() {
        let q = QueryBuilder::fuzzy()
            .term("laptop")
            .and("gaming")
            .not("refurbished")
            .build();
        let json = serde_json::to_value(&q).unwrap();
        assert_eq!(
            json,
            serde_json::json!({"fuzzy": {"ctx": "laptop AND gaming -refurbished"}})
        );
    }

    #[test]
    fn or_composition() {
        let q = QueryBuilder::fuzzy().term("laptop").or("tablet").build();
        let json = serde_json::to_value(&q).unwrap();
        assert_eq!(
            json,
            serde_json::json!({"fuzzy": {"ctx": "laptop OR tablet"}})
        );
    }

    #[test]
    fn group_query() {
        let q = QueryBuilder::fuzzy()
            .group("laptop OR tablet")
            .and("gaming")
            .build();
        let json = serde_json::to_value(&q).unwrap();
        assert_eq!(
            json,
            serde_json::json!({"fuzzy": {"ctx": "(laptop OR tablet) AND gaming"}})
        );
    }

    #[test]
    fn with_occur() {
        let q = QueryBuilder::fuzzy()
            .term("laptop")
            .occur(OccurMode::Must)
            .build();
        let json = serde_json::to_value(&q).unwrap();
        assert_eq!(
            json,
            serde_json::json!({"occur": "must", "fuzzy": {"ctx": "laptop"}})
        );
    }

    #[test]
    fn build_request_with_pagination() {
        let req = QueryBuilder::fuzzy()
            .term("laptop")
            .limit(10)
            .offset(20)
            .order_by("price", SortDirection::Asc)
            .build_request();

        let json = serde_json::to_value(&req).unwrap();
        assert_eq!(json["query"]["fuzzy"]["ctx"], "laptop");
        assert_eq!(json["limit"], 10);
        assert_eq!(json["offset"], 20);
        assert_eq!(json["order_by"], "price");
        assert_eq!(json["sort"], "asc");
    }

    #[test]
    fn semantic_builder_builds_a_semantic_clause() {
        // fixtures/query-builder/build.json → QRY-010-semantic
        let req = QueryBuilder::semantic()
            .term("movies about a man who loses his memory")
            .build_request();
        assert_eq!(
            serde_json::to_value(&req).unwrap(),
            serde_json::json!({
                "query": { "semantic": { "ctx": "movies about a man who loses his memory" } }
            })
        );

        let q = QueryBuilder::semantic()
            .term("tom hanks movies")
            .occur(OccurMode::Must)
            .build();
        assert_eq!(
            serde_json::to_value(&q).unwrap(),
            serde_json::json!({ "occur": "must", "semantic": { "ctx": "tom hanks movies" } })
        );
    }

    #[test]
    fn escape_backslashes_every_reserved_character() {
        // fixtures/query-builder/build.json → QRY-020-escape
        assert_eq!(
            escape(r#"C++ (2nd ed.): "Tips" ~ * !"#),
            r#"C\+\+\ \(2nd\ ed.\)\:\ \"Tips\"\ \~\ \*\ \!"#
        );
        assert_eq!(escape(r"a,b^c`d{e}f[g]h\i"), r"a\,b\^c\`d\{e\}f\[g\]h\\i");
    }

    #[test]
    fn escape_covers_comparison_signs_and_the_single_quote() {
        // fixtures/query-builder/build.json → QRY-020-escape-comparison-and-quote
        assert_eq!(escape(">10 <=5 O'Brien"), r"\>10\ \<=5\ O\'Brien");
    }

    #[test]
    fn escape_covers_every_whitespace_character_and_a_leading_minus() {
        // fixtures/query-builder/build.json → QRY-020-escape-whitespace-and-leading-minus
        assert_eq!(
            escape("-a\tb\nc\u{a0}d\u{2003}e\u{85}f\u{b}g-h"),
            "\\-a\\\tb\\\nc\\\u{a0}d\\\u{2003}e\\\u{85}f\\\u{b}g-h"
        );
    }

    #[test]
    fn escape_leaves_characters_that_are_not_whitespace_to_the_engine() {
        // fixtures/query-builder/build.json → QRY-020-escape-not-whitespace
        assert_eq!(
            escape("k\u{feff}l\u{1c}m\u{1f}n"),
            "k\u{feff}l\u{1c}m\u{1f}n"
        );
    }

    #[test]
    fn escape_marks_operator_words_in_capitals_only() {
        // fixtures/query-builder/build.json → QRY-020-escape-reserved-word,
        // QRY-020-escape-reserved-word-lowercase
        for word in ["AND", "OR", "NOT", "IN"] {
            assert_eq!(escape(word), format!("\\{word}"));
        }
        for value in ["or", "Or", "in", "IN-7", "ORE", "NOTE"] {
            assert_eq!(escape(value), value);
        }
    }

    #[test]
    fn escape_marks_only_the_regular_expression_shape() {
        // fixtures/query-builder/build.json → QRY-020-escape-regex-shape,
        // QRY-020-escape-facet-path
        assert_eq!(escape("/sku/"), r"\/sku/");
        assert_eq!(escape("/a b/"), r"\/a\ b/");
        for value in ["/fiction/sci", "/a", "//", "/", "a/b/"] {
            assert_eq!(escape(value), value);
        }
    }

    #[test]
    fn escape_leaves_plain_values_unchanged() {
        // fixtures/query-builder/build.json → QRY-020-escape-plain
        assert_eq!(escape("dark-fantasy_2024"), "dark-fantasy_2024");
        assert_eq!(escape("SKU-1"), "SKU-1");
    }

    #[test]
    fn compare_op_display() {
        assert_eq!(CompareOp::Gt.to_string(), ">");
        assert_eq!(CompareOp::Lt.to_string(), "<");
        assert_eq!(CompareOp::Gte.to_string(), ">=");
        assert_eq!(CompareOp::Lte.to_string(), "<=");
    }
}
