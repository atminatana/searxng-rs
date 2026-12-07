# PROJECT_MAP.md

## Проект
`searxng-rs` — метапоисковик на Rust, порт ядра SearXNG.

## Структура
```
src/
  lib.rs                — wiring модулей (api, config, engine, mcp, query, search)
  main.rs               — запуск CLI, выполнение команд и init_tracing
  cli.rs                — аргументы и описания команд CLI
  config.rs             — загрузка TOML, Config и публичные типы
  config/               — настройки приложения, поиска и движков по секциям
  query.rs              — RawTextQuery, EngineRef и выбор движков
  query/parsers.rs       — Парсеры !bang / :filter / <timeout>
  engine/
    mod.rs              — Engine trait и публичные реэкспорты
    error.rs            — EngineError и сопоставление HTTP-статусов
    registry.rs         — EngineRegistry и сокращения движков
    types.rs            — Параметры, спецификации и результаты движков
    http.rs             — общий reqwest::HttpClient
    xpath_engine.rs     — custom engines (XPath)
    json_engine.rs      — custom engines (JSON-path)
    engines/            — 22 встроенных движка: google, google_news, google_images, bing,
                          bing_news, bing_images, duckduckgo, wikipedia, wikidata, brave, yandex, yahoo,
                          baidu, naver, startpage, github, gitlab, npm, pypi, docker_hub,
                          crates, hackernews (в searxng-rs.toml включены 14 — см. Статус)
  search/
    mod.rs              — Orchestration: parallel engine jobs, timeouts, merging, ranking;
                          per-engine guards (suspension → cache → rate limit → request)
    suspension.rs       — Приостановка движка после ошибок (порт SuspendedStatus из SearXNG)
    cache.rs            — Кэш результатов движков (ADR 0002)
    rate_limit.rs       — Минимальный интервал между запросами к движку (ADR 0003)
    models.rs           — SearchQuery
    response.rs         — EngineOutcome, SearchResponse
    results.rs          — ResultContainer, dedup, scoring
  api/
    mod.rs              — axum JSON API (/healthz, /search) + серверный логинг
  mcp/
    mod.rs              — Публичные точки входа MCP
    args.rs             — Аргументы инструментов
    server.rs           — SearchMcpServer и обработчики инструментов
    transport.rs        — Запуск stdio и маршрутизация Streamable HTTP
docs/
  server-logging.md     — Описание серверного логирования (tracing)
  adr/                  — Architecture Decision Records (индекс: adr/README.md)
  spec|plans|done|test|verify/ — этапы значительных задач (TL); id = YYYY-MM-DD-slug
```

## Сборка / тесты
```bash
cargo build                  # warning-free
cargo clippy --all-targets    # 0 warnings / 0 errors
cargo test                    # 127 unit + 4 integration, без внешней сети
cargo run -- search "query"
cargo run -- serve            # JSON API + Streamable HTTP MCP on 127.0.0.1:8888
cargo run -- mcp              # MCP stdio server
```

Живые проверки MCP (сеть, реальные движки; stdlib Python):
```bash
python test_mcp.py                              # serve: http://127.0.0.1:8888/mcp
python test_mcp.py http://host:port/mcp         # другой адрес serve
python test_mcp_stdio.py --config searxng-rs.toml [--engines bing]   # mcp (stdio), exit 0/1
```

## Серверный логирование (2026-09-23)
- Библиотека: `tracing` + `tracing-subscriber` (уже были в Cargo.toml)
- Базовая конфигурация: `init_tracing(debug, is_stdio_mcp)` в `main.rs`
- Консоль используется в обеих сборках. Файл `searxng-rs.log` (без ANSI) открывается только в отладочной сборке.
- Консоль = stdout для всех команд, **кроме `mcp` (stdio)**: там stdout — канал JSON-RPC, поэтому логи идут в stderr без ANSI (2026-10-07, фикс «bing не отвечает через MCP»; регрессия — `tests/mcp_stdio.rs`)
- Отладочная сборка перезаписывает файл при старте; релизная его не открывает.
- Фильтр детерминированный: `EnvFilter::new("searxng_rs={level},reqwest=warn")`, level = trace при `general.debug = true`, иначе info (`RUST_LOG` не влияет)
- Логируются: `api::search`, `api::config`, `mcp::search`, `mcp::engine_status`, `search::SearchEngine::search` (TRACE: исходы движков, кэш, ожидание слота), движки (`[CALL]/[RESP] engine::<name>`), `WARN [ENGINE] <name> suspended`
- Формат консоли: `{LEVEL}  [{PREFIX}] {message}` — INFO (синий), WARN (жёлтый), ERROR (красный)
- Детали в `docs/server-logging.md`

## Статус
- Конфигурация разделена на внутренние модули; публичные пути `config::*` сохранены ([ADR 0004](docs/adr/0004-config-sections.md)).
- `searxng-rs.toml`: в `[engines]` 14 движков (секция заменяет встроенный список; отсутствующие имена не регистрируются). Категория general по умолчанию: bing, duckduckgo, wikipedia, wikidata, yandex, naver; it/news/images — по явному запросу.
- 2026-10-07 из конфига убраны нерабочие из текущей сети: google, google_news, google_images (403), baidu, startpage (CAPTCHA), pypi (JS-challenge), brave, yahoo (тайм-ауты). Код движков сохранён — вернуть строкой в `[engines]`.
- bing: локаль передаётся только как `setlang=<основной язык>`, без `mkt` и `cc` — отступление от SearXNG, см. [ADR 0001](docs/adr/0001-bing-locale-setlang-only.md).
- Язык `all` (любой регистр, MCP `language`, API или `:all` в запросе) и пустой язык = язык не задан: `EngineParams::language()` возвращает `None`, `:all` вырезается из текста запроса.
- Внутренняя структура `engine`, `search`, `mcp`, `query` и CLI разнесена по ответственности; прежние публичные пути сохранены ([ADR 0011](docs/adr/0011-refactor-large-files.md)).
- MCP `engine_status`: описание больше не перечисляет все модули, а говорит, что список берётся из конфига и только эти имена допустимы в `search`. Вывод отсортирован по популярности сервиса (`ENGINES_BY_POPULARITY` в `src/mcp/server.rs`, все 22 встроенных модуля); движки вне списка (custom) — в конце по алфавиту.
- Сборка чистая, clippy чистая, 131 тест проходит (127 модульных и 4 интеграционных).
- GitHub Actions запускает сборку, Clippy и тесты на Windows и Linux; сквозные тесты HTTP API и MCP stdio используют локальный JSON-движок ([ADR 0006](docs/adr/0006-cross-platform-offline-ci.md)).
- Лимит `search.max_page` применяется в CLI, API и MCP до вызова движков ([ADR 0005](docs/adr/0005-search-page-limit.md)). Старые `allowed_formats` и `autocomplete` игнорируются.
- HTTP API возвращает в поле `query` текст, переданный поисковым движкам, в том числе при пустой выдаче.
- Базовый бюджет поиска берётся из `search.default_timeout`. CLI, HTTP API и MCP используют один приоритет выбора: явные имена → `!bang` → включённые движки `general` ([ADR 0007](docs/adr/0007-search-timeout-and-selection.md)).
- `[search].safesearch` (также `safe_search`) задаёт уровень SafeSearch для CLI, API и MCP при отсутствии явного значения. `[[engines.custom]].type` выбирает XPath или JSON; прежняя таблица `kind` тоже поддерживается.
- DuckDuckGo: движок запрашивает только первую страницу. Для следующих возвращает `pagination is not supported` без приостановки; CAPTCHA от сервиса по-прежнему приостанавливает движок.
- Wikipedia отправляет собственный `User-Agent` с версией проекта и ссылкой на репозиторий ([ADR 0009](docs/adr/0009-wikipedia-user-agent.md)).
- Wikidata (`!wd`) ищет элементы по названиям и синонимам и возвращает карточки с `Q`-идентификатором ([ADR 0010](docs/adr/0010-wikidata-entity-search.md)). Заголовок идентификации клиента общий с Wikipedia.
- Доверие поисковиков (задача `2026-10-07-engine-trust`): движок после CAPTCHA/403/429/тайм-аута приостанавливается на время из `[search.suspended_times]` / `ban_time_on_fail` (порт SearXNG; успех сбрасывает счётчик; клиент MCP видит `engine suspended: <причина>; Ns left`); результаты движков кэшируются (`cache_ttl`, `cache_max_entries`, ADR 0002); запросы к одному движку разделены `engine_min_interval` (ADR 0003); HTTP-клиент хранит cookie сайтов и сливает их с явными cookie движков; заголовки навигации Firefox и User-Agent без приписки (как `gen_useragent()` в SearXNG).
- MCP `search` без результатов: `no results[; unknown engine: <имена не из реестра>][; engine errors: <engine>: <причина>; ...]` (ошибки отсортированы по имени движка); без проблем — просто `no results`. При наличии результатов ответ — JSON-массив, как раньше. Пустые имена в `engines` отбрасываются общим разбором `select_engine_refs` в `src/query.rs`.
- MCP `search` с `include_diagnostics: true` возвращает объект с выдачей, ошибками отдельных движков и неизвестными именами, включая частичный успех ([ADR 0008](docs/adr/0008-mcp-search-diagnostics.md)).
- MCP транспорты: stdio (`mcp`) и Streamable HTTP — только в `serve` на `/mcp` (отдельная команда `sse` и поле `mcp.sse_port` удалены 2026-10-07; старое поле в конфиге игнорируется).
- Логирование: все серверные функции логируют вызов с аргументами и ответ через `tracing`.

## Бэклог движков
См. `NEW_ENGINES.md` — оригинальные SearXNG движки, не связанные с видео/аудио, ещё не портированы.
