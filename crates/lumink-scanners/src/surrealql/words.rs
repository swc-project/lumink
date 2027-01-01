//! Fold once in the scanner. Keep the VS Code vocabulary separate from
//! identifier positions where keyword-shaped names are legal.

use super::Part;

pub(super) fn classify(word: &str) -> Part<'static> {
    match word {
        "true" | "false" => Part::Boolean,
        "null" | "none" => Part::Void,
        "before" | "after" => Part::Position,
        "diff" | "full" => Part::Literal,
        "and" | "or" | "contains" | "containsany" | "containsall" | "containsnone"
        | "containsnot" | "containssome" | "inside" | "allinside" | "anyinside" | "noneinside"
        | "notinside" | "outside" | "intersects" => Part::WordOperator,
        "is" => Part::Is,
        "cosine_normalized" | "inner_product" | "chebyshev" | "euclidean" | "manhattan"
        | "minkowski" | "hamming" | "jaccard" | "pearson" | "cosine" => Part::Distance,
        "edgengram" | "lowercase" | "uppercase" | "snowball" | "mapper" | "ascii" | "ngram" => {
            Part::Filter
        }
        "segment" | "blank" | "camel" | "class" | "punct" => Part::Tokenizer,
        "eddsa" | "es256" | "es384" | "es512" | "hs256" | "hs384" | "hs512" | "ps256" | "ps384"
        | "ps512" | "rs256" | "rs384" | "rs512" | "jwks" => Part::TokenType,
        "f16" | "f32" | "f64" | "i8" | "i16" | "i32" | "i64" | "u8" => Part::IndexType,
        _ if keyword(word) => Part::Keyword,
        _ => Part::Identifier,
    }
}

#[rustfmt::skip]
fn keyword(word: &str) -> bool {
    matches!(word,
        "access" | "add" | "algorithm" | "all" | "alpha" | "alter" | "always" | "analyze"
        | "analyzer" | "any" | "api" | "as" | "asc" | "ascending" | "assert" | "async" | "at"
        | "audience" | "authenticate" | "auto" | "backend" | "batch" | "bearer" | "begin"
        | "bindings" | "bm25" | "break" | "bucket" | "by" | "cancel" | "capabilities" | "capacity"
        | "cascade" | "changefeed" | "changes" | "collate" | "columns" | "comment" | "commit"
        | "compact" | "compatibility" | "complexity" | "computed" | "concurrently" | "config"
        | "constraint" | "content" | "context" | "continue" | "create" | "database" | "db"
        | "default" | "defer" | "define" | "definer" | "degree" | "delete" | "depth" | "desc"
        | "descending" | "digest" | "dimension" | "diskann" | "dist" | "distance" | "distinct"
        | "doc_ids_cache" | "doc_ids_order" | "doc_lengths_cache" | "doc_lengths_order" | "drop"
        | "duplicate" | "duration" | "edges" | "efc" | "else" | "end" | "enforced" | "event"
        | "exclude" | "existing" | "exists" | "expired" | "explain" | "expunge"
        | "extend_candidates" | "extension" | "fallback" | "fetch" | "field" | "fields"
        | "filters" | "flexible" | "for" | "format" | "from" | "fulltext" | "function"
        | "functions" | "get" | "grant" | "graphql" | "graphql_alias" | "graphql_deprecated"
        | "group" | "hashed_vector" | "highlights" | "hnsw" | "if" | "ignore" | "in" | "include"
        | "index" | "info" | "inline" | "insert" | "into" | "introspection" | "invoker"
        | "isolation" | "issuer" | "jwt" | "keep_pruned_connections" | "key" | "kill" | "kv"
        | "l_build" | "let" | "level" | "lightweight" | "limit" | "live" | "lm" | "m" | "m0"
        | "materialize" | "max" | "maxdepth" | "merge" | "middleware" | "migrate" | "module"
        | "mtree" | "mtree_cache" | "namespace" | "no" | "noindex" | "normal" | "not" | "ns"
        | "nulls" | "numeric" | "omit" | "on" | "only" | "option" | "order" | "original" | "out"
        | "overwrite" | "parallel" | "param" | "passhash" | "passscram" | "password" | "patch"
        | "permissions" | "postings_cache" | "postings_order" | "prepare" | "purge" | "put"
        | "query_timeout" | "read" | "readonly" | "rebuild" | "record" | "reference"
        | "references" | "refresh" | "reject" | "relate" | "relation" | "remove" | "rename"
        | "replace" | "retry" | "return" | "revoke" | "revoked" | "roles" | "root" | "rows" | "sc"
        | "schemaful" | "schemafull" | "schemaless" | "scope" | "search" | "security" | "select"
        | "sequence" | "session" | "set" | "show" | "signatures" | "signer" | "signin" | "signup"
        | "since" | "sleep" | "spatial" | "split" | "sql" | "staleness" | "start" | "strict"
        | "structure" | "system" | "table" | "tables" | "tb" | "tempfiles" | "terms_cache"
        | "terms_order" | "then" | "throw" | "timeout" | "to" | "token" | "tokenizers" | "trace"
        | "transaction" | "type" | "undeclared" | "unique" | "unset" | "unsigned" | "update"
        | "upsert" | "url" | "use" | "user" | "using" | "value" | "values" | "version" | "when"
        | "where" | "with" | "withaccess"
    )
}
