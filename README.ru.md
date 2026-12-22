<div align="center">

<p><a href="README.md">English</a> &nbsp;·&nbsp; <strong>Русский</strong></p>

<img src="docs/assets/logo.svg" width="76" height="76" alt="proxy-manager" />

<h1>proxy-manager</h1>

<p>
  <strong>Субмиллисекундный мультипроектный L4 прокси-роутер, чекер уровня антидетектов и аллокатор липких слотов.</strong><br />
  Единый Rust-бинарник 11 МБ со встроенным Web UI, lock-free маршрутизацией на <code>ArcSwap</code> и без терминации TLS.
</p>

<p>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-2ea043?style=flat-square" alt="Лицензия MIT" /></a>
  <img src="https://img.shields.io/badge/rust-edition%202024-f74c00?style=flat-square&logo=rust&logoColor=white" alt="Rust Edition 2024" />
  <img src="https://img.shields.io/badge/protocols-HTTP%20CONNECT%20%2B%20SOCKS5-0969da?style=flat-square" alt="HTTP CONNECT + SOCKS5" />
  <img src="https://img.shields.io/badge/binary-11.0%20MB%20single%20exe-30363d?style=flat-square" alt="Единый бинарник 11.0 МБ" />
</p>

<p>
  <a href="#поднять-за-1-копипаст-ии-агент">Быстрый деплой агентом</a> &nbsp;·&nbsp;
  <a href="#ручной-запуск">Ручной запуск</a> &nbsp;·&nbsp;
  <a href="#архитектура">Архитектура</a> &nbsp;·&nbsp;
  <a href="#web-ui">Web UI</a> &nbsp;·&nbsp;
  <a href="#бенчмарки">Бенчмарки</a> &nbsp;·&nbsp;
  <a href="docs/configuration.md">Конфигурация</a> &nbsp;·&nbsp;
  <a href="docs/api.md">REST API</a>
</p>

<img src="docs/assets/hero-proxies.webp" width="100%" alt="Web UI proxy-manager: таблица прокси, правый Peek-инспектор с выбором TCP/p0f-отпечатка ShardX и плавающий Bulk Action Dock" />

</div>

<table align="center">
  <tr>
    <td align="center" valign="top" width="25%"><h3>+38 µs</h3>p50 оверхед L4-релея<br /><sub>90 µs p50 · 126 µs p99 SLO</sub></td>
    <td align="center" valign="top" width="25%"><h3>0</h3>терминации TLS<br /><sub>JA4 <code>curl_cffi</code> и MTProto целы</sub></td>
    <td align="center" valign="top" width="25%"><h3>11.0 МБ</h3>единый бинарник + UI<br /><sub>без Node, Python и внешних БД</sub></td>
    <td align="center" valign="top" width="25%"><h3>5.8 МБ</h3>private RAM в простое<br /><sub>~47 КиБ на активный туннель</sub></td>
  </tr>
</table>

`proxy-manager` централизует HTTP/SOCKS5-прокси сразу для нескольких бэкенд-проектов, ботов и парсеров (`curl_cffi`, `httpx`, `reqwest`, `kurigram`/`pyrogram`, WebSocket, Telegram MTProto). Клиентские сервисы ходят через стабильные учётные данные липкого слота (`slot_id:slot_token`) на одном локальном порту — никогда не видят реальные пароли апстрим-прокси и не требуют рестарта при сбое или горячей замене.

---

## Поднять за 1 копипаст (ИИ-агент)

Вставьте этот промпт в **Claude Code**, **Cursor**, **Codex** или **Antigravity**, чтобы развернуть `proxy-manager` на Windows, Linux или в Docker, проверить оба контура и при желании сразу подключить первый клиентский проект:

```text
Разверни proxy-manager (https://github.com/alenkimov/proxy-manager) на этой машине и проверь готовность.

1. Определи моё окружение и выбери оптимальный способ запуска (уточни, только если есть сомнения):
   - Windows (десктоп): клонируй репозиторий, собери встроенный UI (`cd ui && npm ci && npm run build`) и release-бинарник (`cargo build --release --bin proxy-manager`), затем запусти `.\target\release\proxy-manager.exe --open-ui` (работает в системном трее Windows, данные в `%LOCALAPPDATA%\proxy-manager` или `--data-dir ./data`).
   - Linux (единый бинарник): собери UI + `cargo build --release --bin proxy-manager` и запусти `PM_BIND_PROXY=127.0.0.1:1080 PM_BIND_UI=127.0.0.1:8090 ./target/release/proxy-manager --headless --data-dir ./data` (при необходимости предложи systemd-юнит).
   - Docker: запусти `docker compose up -d --build` (режим bridge: `127.0.0.1:1080` и `127.0.0.1:8090` на хосте, `proxy-manager:1080` внутри Docker-сети). Если нужна минимальная задержка loopback на Linux — переключи `docker-compose.yml` на `network_mode: host` с `PM_BIND_PROXY=127.0.0.1:1080` и `PM_BIND_UI=127.0.0.1:8090` (никогда не открывай `:8090` в публичный интернет).

2. Проверь оба контура после запуска:
   - Control Plane: `curl -fsS http://127.0.0.1:8090/healthz` должен вернуть `{"status":"ok", ...}`.
   - Data Plane: проверь, что `127.0.0.1:1080` слушает TCP (на неавторизованный HTTP CONNECT отвечает `407`).

3. Спроси, нужно ли сразу подключить первый клиентский проект (`curl_cffi`, `httpx`, `reqwest` или `kurigram`/`pyrogram`). Если да:
   - Помоги импортировать хотя бы один прокси через Web UI `http://127.0.0.1:8090` или `POST /api/v1/proxies/import`.
   - Создай проект (`POST /api/v1/projects`) и выдели липкий слот (`POST /api/v1/slots/ensure`), затем подключи `slot.http_proxy_url` (для `curl_cffi`/`httpx`/`reqwest`) или `slot.socks5_proxy_url` (для `kurigram`/`pyrogram`) без хранения реальных паролей апстрим-прокси в коде клиента.
```

---

## Ручной запуск

### Windows (единый бинарник + системный трей)
```powershell
cd ui; npm ci; npm run build; cd ..
cargo build --release --bin proxy-manager
.\target\release\proxy-manager.exe --open-ui
```

### Docker Compose (`bridge` или Linux `network_mode: host`)
```bash
docker compose up -d --build
```
- **Режим `bridge` (по умолчанию):** хостовые процессы подключаются к `127.0.0.1:1080` (Data Plane) и `http://127.0.0.1:8090` (Web UI / API); контейнеры в той же Docker-сети — к `proxy-manager:1080`.
- **Linux `network_mode: host`:** закомментируйте `ports:` и раскомментируйте `network_mode: host` в [`docker-compose.yml`](docker-compose.yml), указав `PM_BIND_PROXY=127.0.0.1:1080` и `PM_BIND_UI=127.0.0.1:8090`.

### Linux (единый headless-бинарник)
```bash
cd ui && npm ci && npm run build && cd ..
cargo build --release --bin proxy-manager
PM_BIND_PROXY=127.0.0.1:1080 PM_BIND_UI=127.0.0.1:8090 ./target/release/proxy-manager --headless --data-dir ./data
```

### Подключение клиентов
```python
# curl_cffi (HTTP CONNECT — оригинальный TLS-отпечаток JA3/JA4/HTTP2 не тронут)
proxies = {"https": "http://<slot_id>:<slot_token>@127.0.0.1:1080"}

# httpx / reqwest (HTTP CONNECT или SOCKS5h)
proxy_url = "http://<slot_id>:<slot_token>@127.0.0.1:1080"  # или socks5h://...

# kurigram / pyrogram (Telegram MTProto поверх SOCKS5 — 0 утечек пароля апстрима в логи)
proxy = {"scheme": "socks5", "hostname": "127.0.0.1", "port": 1080, "username": "<slot_id>", "password": "<slot_token>"}
```

### Нужны прокси?
`proxy-manager` работает с любыми HTTP/SOCKS5-прокси. Если нужна нативная синхронизация по API (автоимпорт, точные сроки, алерты баланса и смена TCP/p0f-отпечатка ОС), из коробки встроена интеграция с [**ShardX**](https://shardx.com?ref=3346) *(реферальная ссылка — поддерживает развитие проекта)*.

> [!NOTE]
> Control Plane (`:8090`) не имеет встроенной авторизации и по умолчанию слушает только `127.0.0.1:8090`. Держите его на localhost, внутри приватной Docker-сети или за reverse-proxy с аутентификацией / VPN.

---

## Архитектура

`proxy-manager` запускает **два строго изолированных Tokio-рантайма** внутри одного бинарника: массовый чек прокси, обновление фидов и запись в SQLite в Control Plane никогда не добавляют джиттер активным туннелям Data Plane.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/architecture-dark.svg" />
    <source media="(prefers-color-scheme: light)" srcset="docs/assets/architecture-light.svg" />
    <img src="docs/assets/architecture-dark.svg" width="100%" alt="Архитектура proxy-manager: разделение Data Plane (:1080) и Control Plane (:8090)" />
  </picture>
</p>

- **Lock-free горячий путь (`pm-dataplane`):** каждое подключение на `:1080` подсматривает 1-й байт (`0x05` → SOCKS5 RFC 1928/1929; иначе HTTP `CONNECT` / plain HTTP), проверяет токен слота через constant-time BLAKE3, читает иммутабельный `ArcSwap<RoutingSnapshot>` и пробрасывает байты через `copy_bidirectional_with_sizes` (буферы `16 KiB`) — ноль мьютексов и ноль обращений к БД.
- **Атомарный hot-swap и точечная отмена туннелей:** Control Plane компилирует новый `RoutingSnapshot` и атомарно подменяет указатель через `ArcSwap::store`. `ActiveTunnelRegistry` отменяет туннели выборочно по слоту, прокси или конкретной паре `(proxy, domain)` — остальные домены продолжают работать без обрыва.
- **Неблокирующая обратная связь:** ошибки апстримов, pre-flight фейловеры и счётчики трафика уходят в Control Plane через ограниченный канал `mpsc::try_send` (ёмкость `4 096`).

---

## Возможности

| Уровень | Что реализовано в коде |
| :--- | :--- |
| **L4 Data Plane (`:1080`)** | Один порт для `HTTP CONNECT`, plain HTTP и `SOCKS5`; чистый TCP passthrough без терминации TLS; кросс-протокольная трансляция (например, SOCKS5-клиент → HTTP-апстрим и обратно); pre-flight failover при `402` / `407` / TCP-ошибке / таймауте до ответа `200 Established` (до 3 кандидатов, таймаут 4 с на попытку); 1-click hot-swap; распознавание 9 официальных Telegram MTProto DC CIDR до коннекта + read-only 20 мс TLS SNI peek на raw IPv4 `:443`. |
| **Мультипроектный `SlotAllocator`** | Липкие квоты `1..N` аккаунтов на домен (`s_<project>_<ulid>`); безопасное переиспользование одного прокси проектами с непересекающимися доменами; жёсткая защита от коллизий на `exclusive_domains`; пер-доменные баны и `slot_domain_overrides` (пауза на одном сайте не затрагивает остальные); режимы изоляции `shared_by_domain` и `exclusive_proxy`; ранжирование кандидатов (пересечение доменов → EWMA-латентность → чистота IP → разнообразие `/24` и ASN → запас до истечения срока); массовая эвакуация `swap-all` с `dry_run`-планом; stateless-пулы `pool.<tag>.<project>`. |
| **Чекер и офлайн IP-интеллект** | Асинхронный чекер Tier 0–3 (`--check-concurrency`, по умолчанию 32, макс. 64): **Tier 0** честный L4-зонд `CONNECT` / SOCKS5 `ATYP=0x03` (`6 с` шаг / `12 с` дедлайн, автодетект `402`); **Tier 1** Exit IP + Geo/ASN + локальное обогащение `< 1 µs` через `mmap` MaxMind GeoLite2 (`City`/`ASN`), `stamparm/ipsum` и `X4BNet/lists_vpn`; **Tier 2** пассивный фрод-скоринг `ipapi.is` напрямую с Control Plane (мимо прокси); **Tier 3** доменные HTTPS-зонды. Виртуализированный `ProxyBulkEditor` парсит смешанные антидетект-форматы со строгим RFC 3986 и дедупликацией резидентских сессий по BLAKE3. |
| **Мобильная ротация и ShardX Cloud** | Ротация IP по вебхуку с контролем cooldown, DNS-проверкой SSRF (блокирует loopback, link-local / cloud metadata `169.254/16`, RFC 1918, CGNAT и IPv6 ULA без явного `--allow-private-rotation`) и поллингом смены exit IP (8×3 с). Встроенная интеграция [**ShardX Cloud API**](https://shardx.com?ref=3346): ежечасный синк DC/ISP заказов и прокси, баланс кошелька и алерты низкого баланса по автопродлениям в ближайшие 72 ч, полоски остатка резидентского трафика, продление заказов (`Idempotency-Key`) и переключатель автопродления, управление `del-np` («не продлевать этот IP») и TCP/p0f-отпечатком ОС (`win11` / `win10` / `macos` / `ios` / `android` / `linux`). |
| **Vault, телеметрия и эксплуатация** | Шифрование секретов в покое через AES-256-GCM `SecretVault` (`PM_MASTER_KEY` или автогенерируемый `master.key` с правами `0600`) — `GET`-роуты и логи не возвращают пароли, rotation URL и API-ключи; аудит явного раскрытия секрета и опциональный `lease` (`allow_direct_credentials`). Асинхронная пакетная L7-телеметрия (`POST /api/v1/telemetry/events`) в одной SQLite WAL транзакции (`403` ×3 → пауза 15 мин, `429` ×5 → пауза 10 мин). Health & Alerts с 24 ч Ack-снозом, Ack-All и авторезолвом. Встроенный EN/RU AI Integration Prompt, мгновенное переключение EN/RU без рестарта для Web UI, бэкенд-алертов и системного трея Windows. |

---

## Web UI

Интерфейс встроен в единый бинарник через `rust-embed`, обновляется в реальном времени по SSE (`/api/v1/events`) с `requestAnimationFrame`-батчингом и автоматически подстраивается под системную тему ОС.

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/assets/bulk-editor.webp" alt="Редактор массового импорта прокси с подсветкой синтаксиса и дедупликацией" /><br />
      <strong>Массовый редактор импорта</strong><br />
      Виртуализированный редактор с live-подсветкой смешанных HTTP/SOCKS5/colon-форматов, <code>{Label}</code>, rotation URL, <code>#тегов</code>, поиском дубликатов/ошибок и очисткой в 1 клик.
    </td>
    <td width="50%" valign="top">
      <img src="docs/assets/slots-view.webp" alt="Матрица проектов и липких слотов" /><br />
      <strong>Проекты и матрица слотов</strong><br />
      Настройка <code>exclusive_domains</code> и квот <code>1..N</code>, контроль активных пер-доменных override-маршрутов, копирование HTTP/SOCKS5 URL слота и 1-click hot-swap.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/assets/providers-view.webp" alt="Интеграция ShardX Cloud API и офлайн-фиды чистоты IP" /><br />
      <strong><a href="https://shardx.com?ref=3346">ShardX Cloud</a> и офлайн-фиды</strong><br />
      Баланс кошелька, ближайшие автопродления, резидентский трафик и управление заказами рядом с локальными фидами <code>&lt; 1 µs</code> (<code>ipsum</code>, <code>X4BNet</code>, MaxMind MMDB).
    </td>
    <td width="50%" valign="top">
      <img src="docs/assets/health-alerts.webp" alt="Здоровье, алерты и матрица пер-доменных статусов" /><br />
      <strong>Здоровье, алерты и пер-доменная матрица</strong><br />
      Алерты по <code>402</code>, доменным паузам и истекающим прокси с авторезолвом и кнопкой Unban, плюс счётчики <code>L4 / 403 / 429 / 200</code> и EWMA-пинг по каждому домену.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/assets/integration-view.webp" alt="Встроенный генератор AI Integration Prompt" /><br />
      <strong>Встроенный AI Integration Prompt</strong><br />
      Генерирует готовый EN/RU-промпт для подключения вашего проекта агентом (с переключателями фоновой L7-телеметрии и миграции со старых прокси).
    </td>
    <td width="50%" valign="top">
      <img src="docs/assets/settings-view.webp" alt="Настройки с мгновенным переключением EN/RU" /><br />
      <strong>Мгновенное переключение EN / RU</strong><br />
      Переключает язык на лету сразу для Web UI, алертов/ошибок бэкенда и нативного меню в системном трее Windows без перезапуска сервиса.
    </td>
  </tr>
</table>

---

## Бенчмарки

Замеры выполнены на боевом release-бинарнике (`proxy-manager.exe`, `opt-level = 3`, `lto = "thin"`, `11.0 МБ`) в изолированном `--headless --data-dir` инстансе.

**Стенд:** Intel Core i9-10900KF (10C/20T @ 3.70 GHz), 64 GB RAM, Windows x64 loopback (`127.0.0.1`), Rust `1.100.0`. Тёплый RTT — 2 000 эхо-запросов по 128 Б (`TCP_NODELAY`) после 100 прогревочных; пропускная способность — 256 МБ (1 поток) и 512 МБ (4 параллельных потока) чанками по 64 КиБ; память замерена через Win32 `GetProcessMemoryInfo`.

### Задержка и пропускная способность (`pm-dataplane`)

| Сценарий | Путь | p50 | p95 | p99 | Разница / примечание |
| :--- | :--- | :---: | :---: | :---: | :--- |
| **Тёплый туннель RTT** (128 Б, 2 000 замеров) | Напрямую → мок-апстрим | `69 µs` | `91 µs` | `122 µs` | базовая линия |
| **Тёплый туннель RTT** (128 Б, 2 000 замеров) | **HTTP CONNECT через Data Plane** | **`107 µs`** | **`148 µs`** | **`196 µs`** | **`+38 µs`** p50 (`0.04 мс`) |
| **Тёплый туннель RTT** (128 Б, 2 000 замеров) | **SOCKS5 → HTTP через Data Plane** | **`108 µs`** | **`157 µs`** | **`197 µs`** | **`+39 µs`** p50 (`0.04 мс`) |
| **Тёплый туннель RTT** (релизный Tokio SLO) | **HTTP CONNECT через Data Plane** | **`90 µs`** | — | **`126 µs`** | `< 0.1 мс` всего (500 замеров) |
| **Холодный CONNECT handshake** (Win loopback\*) | Напрямую → мок-апстрим | `914 µs` | `1 182 µs` | `1 387 µs` | базовая линия (200 коннектов) |
| **Холодный CONNECT handshake** (Win loopback\*) | **HTTP CONNECT через Data Plane** | **`1 831 µs`** | — | — | `+0.92 мс` (1 loopback-хоп + BLAKE3) |
| **Пропускная способность L4 (1 поток, 256 МБ)** | **HTTP CONNECT через Data Plane** | **`104–124 MB/s`** | — | — | `0.83–1.00 Gbps` (напрямую: `137.9 MB/s`) |
| **Пропускная способность L4 (4 потока, 512 МБ)** | **HTTP CONNECT через Data Plane** | **`171–174 MB/s`** | — | — | `1.39 Gbps` (пик `344 MB/s`) |

### Потребление памяти и размер бинарника

| Состояние | Private Bytes | Working Set | Примечание |
| :--- | :---: | :---: | :--- |
| **Простой** (SQLite WAL + `RoutingSnapshot` + встроенный UI) | **`5.8 МБ`** | `20.6 МБ` | Полный Control Plane + Data Plane |
| **100 активных туннелей** (проверено по `/healthz`) | **`10.5 МБ`** | `25.1 МБ` | **`~47 КиБ` private RAM на туннель** (`2 × 16 КиБ` буферы + задача) |
| **Release-бинарник (`proxy-manager.exe`)** | — | **`11.0 МБ`** | Включая сжатый React 19 / Vite 6 Web UI |

*\*Примечание: в Windows loopback системный вызов `TcpStream::connect()` сам по себе даёт ~0.9 мс на хоп; на Linux loopback (`network_mode: host`) задержка холодного хендшейка заметно ниже.*

Воспроизвести встроенные релизные тесты и SLO-замер локально:
```bash
cargo test --workspace --release -- --nocapture
```

---

## Конфигурация и документация

| Переменная | CLI-флаг | По умолчанию | Назначение |
| :--- | :--- | :--- | :--- |
| `PM_BIND_PROXY` | `--bind-proxy` | `127.0.0.1:1080` | Адрес Data Plane (`HTTP CONNECT` + `SOCKS5`) |
| `PM_BIND_UI` | `--bind-ui` | `127.0.0.1:8090` | Адрес Control Plane REST API и встроенного Web UI |
| `PM_DATA_DIR` | `--data-dir` | Авто (`%LOCALAPPDATA%` / `./data`) | Каталог SQLite WAL, `master.key` и офлайн-фидов |
| `PM_HEADLESS` | `--headless` | `false` | Без иконки трея Windows (на Linux/Docker всегда headless) |
| `PM_MASTER_KEY` | *(только env)* | `<data_dir>/master.key` | Опциональный AES-256-GCM ключ (64 hex или 32-байт Base64) |
| `PM_CHECK_CONCURRENCY` | `--check-concurrency` | `32` | Макс. параллельных воркеров массового чека (`1..=64`) |

Подробные справочники (на английском):
- **[Конфигурация, деплой и безопасность](docs/configuration.md)** — все флаги/переменные, systemd-юнит, Docker `bridge` vs `host`, правила SSRF-защиты, подключение MaxMind MMDB и сборка из исходников.
- **[Control Plane REST API и интеграция клиентов](docs/api.md)** — все 31 эндпоинт, SSE-события, схемы `SlotAllocator`, пакетная L7-телеметрия и примеры клиентского кода.

---

## Источники, вдохновение и благодарности

Весь код проекта написан с нуля под лицензией **MIT** (без GPL/AGPL-зависимостей). При проектировании архитектуры, сетевого чекера и UX использованы идеи, спецификации и открытые инструменты следующих проектов:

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

## Лицензия

Распространяется под лицензией [MIT](LICENSE).
