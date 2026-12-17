# proxy-manager

Универсальный сверхбыстрый прокси-сервис для нескольких бэкенд-проектов (снайперы, боты, парсеры: `curl_cffi`, `kurigram`/`pyrogram`, `httpx`, `reqwest`, WebSocket, Telegram MTProto).

## Ключевые возможности
- **Sub-millisecond L4 Data Plane (`:1080`):** один порт для `HTTP CONNECT` и `SOCKS5` (RFC 1928/1929), чистый TCP passthrough **без терминации TLS** (не ломает Cloudflare-отпечаток `curl_cffi` и MTProto), lock-free `ArcSwap<RoutingSnapshot>`, изолированный Tokio runtime.
- **Прозрачный Pre-flight Failover + 1-Click Hot-Swap:** отказ апстрима (`402` / `407` / TCP error / timeout) до `200 Connection Established` переключается на резерв невидимо для бота (0 риска двойной покупки); ручная замена слота в UI без рестарта ботов.
- **Умное распределение между проектами (`SlotAllocator`):** липкие слоты `1..N`, безопасное переиспользование одного прокси проектами с непересекающимися доменами, защита от коллизий на эксклюзивных доменах, пер-доменный бан + `slot_domain_overrides`.
- **Чекер и Web UI уровня антидетектов (`:8090`):** массовый импорт любых форматов с предпросмотром и дедупликацией, Tier 0–3 чекер (честный `CONNECT ATYP=0x03`, Exit IP, Geo/ASN, офлайн чистота `ipsum` + `X4BNet`, пассивный `ipapi.is`, доменный зонд), мобильная ротация IP с SSRF-защитой, AES-256-GCM шифрование секретов.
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
