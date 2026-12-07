use serde::Serialize;

use crate::engine::SearchResult;
use crate::search::{EngineOutcome, SearchResponse};

#[derive(Serialize)]
struct SearchDiagnostics<'a> {
    results: &'a [SearchResult],
    engine_errors: Vec<EngineDiagnostic<'a>>,
    unknown_engines: &'a [String],
    #[serde(skip_serializing_if = "Option::is_none")]
    redirect: Option<&'a str>,
}

#[derive(Serialize, PartialEq, Eq, PartialOrd, Ord)]
struct EngineDiagnostic<'a> {
    engine: &'a str,
    reason: String,
}

fn engine_diagnostics(outcomes: &[EngineOutcome]) -> impl Iterator<Item = EngineDiagnostic<'_>> {
    outcomes.iter().filter_map(|outcome| {
        Some(EngineDiagnostic {
            engine: &outcome.engine,
            reason: outcome.error.as_ref()?.to_string(),
        })
    })
}

pub(super) fn detailed_response(
    response: &SearchResponse,
    unknown_engines: &[String],
) -> serde_json::Result<String> {
    let mut engine_errors: Vec<_> = engine_diagnostics(&response.outcomes).collect();
    engine_errors.sort();

    serde_json::to_string(&SearchDiagnostics {
        results: &response.results,
        engine_errors,
        unknown_engines,
        redirect: response.redirect_url.as_deref(),
    })
}

/// The legacy message keeps errors visible when none of the engines returns a result.
pub(super) fn describe_empty_search(
    unknown_engines: &[String],
    outcomes: &[EngineOutcome],
) -> String {
    let mut engine_errors: Vec<String> = engine_diagnostics(outcomes)
        .map(|error| format!("{}: {}", error.engine, error.reason))
        .collect();
    engine_errors.sort();

    let mut message = "no results".to_string();
    if !unknown_engines.is_empty() {
        message.push_str(&format!("; unknown engine: {}", unknown_engines.join(", ")));
    }
    if !engine_errors.is_empty() {
        message.push_str(&format!("; engine errors: {}", engine_errors.join("; ")));
    }
    message
}
