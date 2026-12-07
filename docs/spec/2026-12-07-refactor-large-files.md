# Рефакторинг: разделение больших файлов и единый стиль

## Цель
Упростить навигацию и поддержку кода, разнеся файлы с несколькими структурами по отдельным модулям и приведя код к единому стилю (rustfmt).

## Границы
- Только внутренняя перестройка, без изменения публичного API.
- Сохранить существующие пути: `crate::engine::SearchResult`, `crate::engine::EngineError`, `crate::engine::EngineParams`, `crate::engine::EngineSpec`, `crate::engine::Engine`, `crate::engine::EngineRegistry`, `crate::search::SearchEngine`, `crate::mcp::SearchMcpServer`, `crate::query::...`, `crate::config::...`.
- Не менять логику, только организацию.

## Критерии приёмки
1. `cargo build --locked`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked` проходят.
2. `cargo fmt --check` чисто.
3. Нет файлов > 1000 строк (кроме автогенерированных).
4. Крупные файлы разделены по ответственности; связанные структуры могут оставаться вместе. Границы описаны в [ADR 0011](../adr/0011-refactor-large-files.md).
