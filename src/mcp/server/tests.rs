use std::time::Duration;

use super::*;
use crate::engine::EngineError;
use crate::query::EngineRef;
use crate::search::EngineOutcome;

fn outcome(engine: &str, error: Option<EngineError>) -> EngineOutcome {
    EngineOutcome {
        engine: engine.to_string(),
        category: "general".to_string(),
        results: Vec::new(),
        suggestions: Vec::new(),
        corrections: Vec::new(),
        answers: Vec::new(),
        error,
        elapsed: Duration::ZERO,
    }
}

#[test]
fn empty_search_without_engine_errors_says_no_results() {
    assert_eq!(describe_empty_search(&[], &[]), "no results");
    assert_eq!(
        describe_empty_search(&[], &[outcome("bing", None)]),
        "no results"
    );
}

#[test]
fn empty_search_lists_engine_errors_sorted_by_engine() {
    let outcomes = [
        outcome("google", Some(EngineError::AccessDenied)),
        outcome("bing", None),
        outcome("brave", Some(EngineError::Timeout)),
    ];
    assert_eq!(
        describe_empty_search(&[], &outcomes),
        "no results; engine errors: brave: request timeout; google: Access denied"
    );
}

#[test]
fn empty_search_lists_unknown_engines_before_engine_errors() {
    let unknown = vec!["yahoo".to_string(), "no_such_engine".to_string()];
    assert_eq!(
        describe_empty_search(&unknown, &[]),
        "no results; unknown engine: yahoo, no_such_engine"
    );
    assert_eq!(
        describe_empty_search(
            &unknown[..1],
            &[outcome("google", Some(EngineError::AccessDenied))]
        ),
        "no results; unknown engine: yahoo; engine errors: google: Access denied"
    );
}

#[test]
fn sorts_engines_by_popularity_with_unranked_last_alphabetically() {
    let mut names = vec!["my_xpath", "crates", "bing", "a_custom", "google", "naver"];
    names.sort_by(|a, b| compare_by_popularity(a, b));
    assert_eq!(
        names,
        vec!["google", "bing", "naver", "crates", "a_custom", "my_xpath"]
    );
}

#[test]
fn popularity_list_names_only_builtin_engines() {
    for name in ENGINES_BY_POPULARITY {
        let spec = EngineSpec {
            name: name.to_string(),
            enabled: true,
            weight: 1.0,
            timeout: None,
            categories: vec![],
            custom: None,
        };
        assert!(
            crate::engine::engines::builtin(&spec).is_some(),
            "not a built-in engine: {name}"
        );
    }
}

fn engine_ref(name: &str, category: &str) -> EngineRef {
    EngineRef {
        name: name.to_string(),
        category: category.to_string(),
    }
}

#[test]
fn blank_engines_list_behaves_like_omitted_one() {
    let bang_refs = vec![engine_ref("bing", "general")];
    for requested in [None, Some(""), Some("   "), Some(","), Some(" , ,")] {
        assert_eq!(
            select_engine_refs(requested, bang_refs.clone()),
            bang_refs,
            "requested={requested:?}"
        );
        assert!(
            select_engine_refs(requested, Vec::new()).is_empty(),
            "requested={requested:?}"
        );
    }
}

#[test]
fn empty_engine_names_from_stray_commas_are_dropped() {
    assert_eq!(
        select_engine_refs(Some(",bing,, ,crates,"), Vec::new()),
        vec![engine_ref("bing", "none"), engine_ref("crates", "none")]
    );
}

#[test]
fn explicit_engines_list_overrides_bang_selection() {
    let bang_refs = vec![engine_ref("bing", "general")];
    assert_eq!(
        select_engine_refs(Some(" duckduckgo , crates "), bang_refs),
        vec![
            engine_ref("duckduckgo", "none"),
            engine_ref("crates", "none")
        ]
    );
}

#[test]
fn finds_only_unregistered_engine_names_once() {
    let config = crate::config::Config::default();
    let client = crate::engine::http::HttpClient::from_config(&config).expect("http client");
    let registry = EngineRegistry::from_config(&config, &client);
    assert!(
        registry.is_loaded("bing"),
        "default config must register bing"
    );

    let mut query = SearchQuery::simple("rust".to_string(), 0);
    query.enginerefs = ["bing", "bign", "", "bign", "no_such_engine"]
        .iter()
        .map(|name| crate::query::EngineRef {
            name: name.to_string(),
            category: "none".to_string(),
        })
        .collect();

    assert_eq!(
        find_unknown_engines(&query, &registry),
        vec!["bign", "no_such_engine"]
    );
}
