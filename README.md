# proxy-manager

Универсальный сверхбыстрый прокси-сервис для нескольких бэкенд-проектов (снайперы, боты, парсеры: `curl_cffi`, `kurigram`/`pyrogram`, `httpx`, `reqwest`, WebSocket, Telegram MTProto).

## Ключевые возможности
- **Sub-millisecond L4 Data Plane (`:1080`):** один порт для `HTTP CONNECT` и `SOCKS5` (RFC 1928/1929), чистый TCP passthrough **без терминации TLS** (не ломает Cloudflare-отпечаток `curl_cffi` и MTProto), lock-free `ArcSwap<RoutingSnapshot>`, изолированный Tokio runtime.
- **Прозрачный Pre-flight Failover + 1-Click Hot-Swap:** отказ апстрима (`402` / `407` / TCP error / timeout) до `200 Connection Established` переключается на резерв невидимо для бота (0 риска двойной покупки); ручная замена слота в UI без рестарта ботов.
- **Умное распределение между проектами (`SlotAllocator`):** липкие слоты `1..N`, безопасное переиспользование одного прокси проектами с непересекающимися доменами, защита от коллизий на эксклюзивных доменах, пер-доменный бан + `slot_domain_overrides`.
- **Чекер и Web UI уровня антидетектов (`:8090`):** массовый импорт любых форматов с live-подсветкой синтаксиса и дедупликацией, Tier 0–3 чекер (честный `CONNECT ATYP=0x03`, Exit IP, Geo/ASN, офлайн чистота `ipsum` + `X4BNet`, пассивный `ipapi.is`, доменный зонд), мобильная ротация IP с SSRF-защитой, AES-256-GCM шифрование секретов.
- **Интеграция провайдеров (ShardX Cloud API):** автосинк активных DC/ISP прокси, реальных сроков и статусов автопродления, баланс кошелька и остаток резидентского трафика, управление `del-np` («не продлевать этот IP») и TCP/p0f отпечатком ОС прямо из инспектора.
- **Единый бинарник:** на Windows — иконка в системном трее + автозапуск + веб-пульт; на Linux — 1 бинарник `--headless` или `docker compose up -d`.

## Быстрый старт (Windows)
```powershell
# Собрать UI (если менялся) и release-бинарник:
cd ui; npm run build; cd ..
cargo build --release --bin proxy-manager

# Запустить с иконкой в системном трее и сразу открыть Web UI:
.\target\release\proxy-manager.exe --open-ui
```
- **Web UI / REST API:** `http://127.0.0.1:8090`
- **Data Plane (HTTP CONNECT + SOCKS5):** `127.0.0.1:1080`
- **Данные (SQLite WAL + `master.key` + офлайн-фиды):** `./data` (меняется через `--data-dir` / `PM_DATA_DIR`).

## Быстрый старт (Linux / Docker)
```bash
docker compose up -d --build
```
Или один бинарник:
```bash
PM_BIND_PROXY=127.0.0.1:1080 PM_BIND_UI=127.0.0.1:8090 ./proxy-manager --headless
```

## Подключение клиентов
- **`curl_cffi`:** `proxy="http://<slot_id>:<slot_token>@127.0.0.1:1080"` *(HTTP CONNECT, 1 локальный RTT, TLS-отпечаток `impersonate` не тронут)*
- **`kurigram` / `pyrogram`:** `proxy={"scheme": "socks5", "hostname": "127.0.0.1", "port": 1080, "username": "<slot_id>", "password": "<slot_token>"}` *(нулевая утечка реального пароля прокси в INFO-логи)*
- **`httpx` / `reqwest`:** `http://<slot_id>:<slot_token>@127.0.0.1:1080` или `socks5h://<slot_id>:<slot_token>@127.0.0.1:1080`

## Тесты и бенчмарки
```powershell
cargo test --workspace --release -- --nocapture
```

## Источники, вдохновение и благодарности

Весь код проекта написан с нуля под лицензией MIT (без заимствования GPL-кода). При проектировании архитектуры, сетевого чекера и UX использованы идеи, спецификации и открытые инструменты следующих проектов:

### Архитектурные паттерны и UX
- **[ProxyShard/ShardBrowser](https://github.com/ProxyShard/ShardBrowser)** (MIT) — честный L4 probe `CONNECT ATYP=0x03` с двойным таймаутом `6s/12s`, дедупликация резидентских прокси по `(protocol, host, port, user, pass)`, строгое RFC 3986 кодирование `userinfo`, алгоритм мобильной ротации IP с опросом смены exit IP (дополнен SSRF-защитой), правая Peek-панель и `requestAnimationFrame`-батчинг массового чека.
- **[Octo Browser](https://docs.octobrowser.net/)** и **[Dolphin Anty](https://docs.dolphin-anty.com/)** — паттерны эргономики таблицы прокси: настройка видимых колонок и плавающий нижний Bulk Action Dock.
- **[monosans/proxy-scraper-checker](https://github.com/monosans/proxy-scraper-checker)** (MIT) — архитектура быстрого async-чекера и офлайн GeoIP/ASN обогащения через `mmap` `maxminddb`.
- **[go-gost/gost](https://github.com/go-gost/gost)** (MIT) — паттерн атомарного immutable hot-swap таблицы маршрутизации.
- **[shadowsocks/shadowsocks-rust](https://github.com/shadowsocks/shadowsocks-rust)** (MIT) и **[plabayo/rama](https://github.com/plabayo/rama)** (MIT / Apache-2.0) — ориентиры по обработке SOCKS5 (RFC 1928/1929), HTTP `CONNECT` и read-only TLS SNI peek поверх `tokio`.

### Офлайн-фиды чистоты IP и GeoIP
- **[stamparm/ipsum](https://github.com/stamparm/ipsum)** (Unlicense) — ежедневный фид подозрительных/скомпрометированных IPv4 со скорингом.
- **[X4BNet/lists_vpn](https://github.com/X4BNet/lists_vpn)** — списки CIDR датацентров и VPN-провайдеров.
- **[oschwald/maxminddb-rust](https://github.com/oschwald/maxminddb-rust)** (ISC) — офлайн-чтение баз MaxMind GeoLite2 (`City` / `ASN`) через `mmap`.

### Ключевые открытые зависимости
- **Rust:** [tokio](https://github.com/tokio-rs/tokio), [axum](https://github.com/tokio-rs/axum), [sqlx](https://github.com/launchbadge/sqlx), [arc-swap](https://github.com/vorner/arc-swap), [reqwest](https://github.com/seanmonstar/reqwest), [rust-embed](https://github.com/pyrossh/rust-embed), [tauri-apps/tray-icon](https://github.com/tauri-apps/tray-icon).
- **Web UI:** [React](https://github.com/facebook/react), [Vite](https://github.com/vitejs/vite), [Lucide](https://github.com/lucide-icons/lucide).

