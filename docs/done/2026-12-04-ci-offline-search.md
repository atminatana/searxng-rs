# CI и офлайн-поиск — отчёт

[ТЗ](../spec/2026-12-04-ci-offline-search.md) · [План](../plans/2026-12-04-ci-offline-search.md) · [ADR 0006](../adr/0006-cross-platform-offline-ci.md)

## COMPLETENESS

Добавлен `.github/workflows/ci.yml` для сборки, Clippy и тестов на Windows и Linux. В Cargo добавлены два сквозных теста: HTTP API и MCP stdio.

## CORRECTNESS

Оба теста регистрируют JSON-движок через TOML, передают запрос локальному источнику и проверяют выдачу. Они обнаружили подмену URL и проходят при недоступном системном прокси. Существующая проверка stdout сохранена.

## EVIDENCE

В Windows успешно исполнены все три команды workflow, 124 теста прошли без падений. Структура YAML проверена. [Тесты](../test/2026-12-04-ci-offline-search.md) · [Верификация](../verify/2026-12-04-ci-offline-search.md).

## ⚠ WARNINGS

Удалённый workflow ещё не запускался; прохождение на GitHub runners, включая Linux, пока не подтверждено.
