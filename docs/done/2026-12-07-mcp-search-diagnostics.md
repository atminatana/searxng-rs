# Диагностика MCP — отчёт

[ТЗ](../spec/2026-12-07-mcp-search-diagnostics.md) · [План](../plans/2026-12-07-mcp-search-diagnostics.md) · [ADR 0008](../adr/0008-mcp-search-diagnostics.md)

## COMPLETENESS

Добавлен `include_diagnostics` для MCP `search`, общая сериализация и покрытие частичных ошибок.

## CORRECTNESS

Явный флаг возвращает результаты и диагностику, включая внутренний редирект. Без флага сохраняются прежние форматы и протокольные ошибки.

## EVIDENCE

Сборка и строгий Clippy прошли, 127 тестов зелёные. [Тесты](../test/2026-12-07-mcp-search-diagnostics.md) · [Верификация](../verify/2026-12-07-mcp-search-diagnostics.md).

## ⚠ WARNINGS

Сквозная проверка нового формата выполнена через MCP stdio; Streamable HTTP использует тот же обработчик, отдельного прогона этого транспорта не было.
