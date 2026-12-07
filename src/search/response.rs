use std::time::Duration;

use crate::engine::{EngineError, EngineResults, SearchResult};

/// Result of running one engine for a query.
#[derive(Debug)]
pub struct EngineOutcome {
    pub engine: String,
    pub category: String,
    pub results: Vec<SearchResult>,
    pub suggestions: Vec<String>,
    pub corrections: Vec<String>,
    pub answers: Vec<String>,
    pub error: Option<EngineError>,
    pub elapsed: Duration,
}

impl EngineOutcome {
    pub(super) fn hydrate(&mut self, result: Result<EngineResults, EngineError>) {
        match result {
            Ok(res) => {
                self.results = res.results;
                self.suggestions = res.suggestions;
                self.corrections = res.corrections;
                self.answers = res.answers;
                self.error = None;
            }
            Err(e) => {
                self.error = Some(e);
            }
        }
    }
}

/// The public search response.
#[derive(Debug, Default, serde::Serialize)]
pub struct SearchResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub redirect_url: Option<String>,
    pub results: Vec<SearchResult>,
    pub suggestions: Vec<String>,
    pub corrections: Vec<String>,
    pub answers: Vec<String>,
    pub unresponsive_engines: Vec<String>,
    #[serde(skip_serializing)]
    pub total_time: Duration,
    #[serde(skip_serializing)]
    pub outcomes: Vec<EngineOutcome>,
}
