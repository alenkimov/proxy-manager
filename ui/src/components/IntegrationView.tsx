import { useMemo, useState } from 'react';
import { Check, Copy, Terminal } from 'lucide-react';
import type { SummaryResponse } from '../types';

interface Props {
  summary: SummaryResponse | null;
  onToast: (msg: string) => void;
}

export function IntegrationView({ summary, onToast }: Props) {
  const [includeTelemetry, setIncludeTelemetry] = useState(true);
  const [includeMigration, setIncludeMigration] = useState(false);
  const [copied, setCopied] = useState(false);

  const localProxyBind = summary?.proxy_bind ?? '127.0.0.1:1080';
  const localUiUrl = summary?.ui_url ?? 'http://127.0.0.1:8090';
  const proxyPort = localProxyBind.split(':')[1] ?? '1080';
  const apiPort = (() => {
    try {
      return new URL(localUiUrl).port || '8090';
    } catch {
      return '8090';
    }
  })();

  const promptText = useMemo(() => {
    const telemetryBlock = includeTelemetry
      ? `\n## 5. Фоновая L7-телеметрия (для пер-доменных банов и авто-failover)\n` +
        `\`proxy-manager\` работает на L4 без расшифровки TLS: он сам ловит TCP-ошибки, таймауты и \`402\`, но **не видит HTTP 403/429 от целевого сайта**.\n` +
        `Реализуй лёгкий фоновый буфер (очередь в памяти + flush раз в 1–2 сек или каждые 20 событий), который **строго ВНЕ горячего пути запросов** (fire-and-forget, не блокируя снайпер/бота и **не пробрасывая исключения** в горячий путь, но логируя rate-limited \`WARNING\` не чаще 1 раза в 60 сек + счётчик дропнутых событий) отправляет батчи в \`POST {PROXY_MANAGER_API_URL}/api/v1/telemetry/events\`:\n` +
        `\`\`\`json\n` +
        `{\n` +
        `  "events": [\n` +
        `    {\n` +
        `      "slot_id": "s_...",\n` +
        `      "domain": "api.target.example",\n` +
        `      "status_code": 403,\n` +
        `      "latency_ms": 145.2,\n` +
        `      "error_code": "cf_403"\n` +
        `    }\n` +
        `  ]\n` +
        `}\n` +
        `\`\`\`\n` +
        `- Шли только по **HTTP-запросам с реальным HTTP-кодом** (\`status_code\`: целое число \`200..599\`; транспортные таймауты без HTTP-ответа не шли — их ловит L4-мониторинг \`proxy-manager\`, а элементы с \`status_code: null\` сервер безопасно пропускает без отклонения батча). Статусы: \`200..399\` (сбрасывает \`fail_streak\` и обновляет EWMA latency), \`402\`, \`403\` (3 подряд → пер-доменный бан на 15 мин + автоматический \`slot_domain_override\` на резервный прокси ТОЛЬКО для этого домена), \`429\` (5 подряд → бан на 10 мин).\n` +
        `- История бизнес-запросов остаётся в БД самого проекта как раньше (можно логировать \`slot_id\` вместо сырого IP/прокси).\n`
      : '';

    const migrationBlock = includeMigration
      ? `\n## 6. Миграция со старых сырых прокси (Vault-граница)\n` +
        `1. Найди в проекте все места хранения/чтения сырых прокси (\`host:port:user:pass\`), старые пулы, чекеры и ретраи.\n` +
        `2. Переведи аккаунты/воркеры на работу через \`slot_id\` (получая слот на старте через \`POST /api/v1/slots/ensure\`), чтобы реальные пароли апстрим-прокси больше не хранились в этом проекте.\n` +
        `3. Не сноси старые таблицы БД разрушительно без бэкапа — сначала переключи код на \`proxy-manager\`, а мёртвый код старых чекеров/ротаторов аккуратно вычисти.\n`
      : `\n## 6. Dual-mode (ОБЯЗАТЕЛЬНО сохранить штатный режим прокси)\n` +
        `- **Не ломай и не удаляй** существующий в проекте механизм работы с прокси.\n` +
        `- Если \`PROXY_MANAGER_API_URL\` не задан или \`PROXY_MANAGER_ENABLED=false\`, проект обязан на 100% работать через свой штатный механизм прокси без каких-либо изменений.\n`;

    return `# Задача: интегрировать внешний сервис \`proxy-manager\` в этот проект

Подключи этот проект к нашему централизованному прокси-сервису **\`proxy-manager\`**.
Все детали конкретного проекта (его \`slug\`, целевые домены, способ запуска — локально или Docker, используемые HTTP/WS/MTProto-клиенты) **определи сам по кодовой базе**.

## 1. Как устроен \`proxy-manager\`
- **Data Plane (порт \`${proxyPort}\`):** единый порт, одновременно принимающий \`HTTP CONNECT\` и \`SOCKS5\` (RFC 1928/1929). Чистый L4 TCP passthrough **без терминации TLS** (~33 µs оверхед — не ломает Cloudflare-отпечаток \`curl_cffi\` и MTProto).
- **Control Plane REST API (порт \`${apiPort}\`, префикс \`/api/v1\`):** проекты, липкие слоты (\`1..N\` аккаунтов на прокси), пер-доменные баны и телеметрия.
- **Липкий слот (Slot):**
  - Каждый аккаунт/воркер идентифицируется строкой \`external_identity_id\` (например \`tg:<id>\`, \`acc:<id>\`, \`worker:1\`).
  - Проект **никогда не получает сырые пароли апстрим-прокси** — вместо этого вызывает идемпотентный \`POST /api/v1/slots/ensure\` и получает постоянные креды слота \`<slot_id>:<slot_token>\`.
  - **Горячая замена без рестарта:** при сбое или ручном Hot-Swap в UI \`proxy-manager\` переключает слот на резервный прокси и рвёт старый TCP-туннель. Следующий коннект с тем же \`slot_id:slot_token\` уже пойдёт через новый прокси — **без рестарта бота и без перечитывания конфига**.
  - **Pre-flight Failover:** если апстрим не отвечает или вернул \`402/407\` до \`200 Connection Established\`, Data Plane прозрачно переключается на резерв ещё до ответа клиенту.
  - **Межпроектное переиспользование:** один прокси безопасно делится между разными проектами с непересекающимися доменами; \`exclusive_domains\` защищены от коллизий.

## 2. Конфигурация и Docker-нюанс
Вынеси настройки в env-переменные (определи дефолты по тому, как запускается этот проект — локально или в Docker):
- \`PROXY_MANAGER_ENABLED\` — \`true\` / \`false\` (включает режим \`proxy-manager\`, если задан \`PROXY_MANAGER_API_URL\`).
- \`PROXY_MANAGER_API_URL\` — Control Plane (локально: \`${localUiUrl}\`, в общей Docker-сети: \`http://proxy-manager:${apiPort}\`, к хосту из Docker: \`http://host.docker.internal:${apiPort}\`).
- \`PROXY_MANAGER_PROXY_ADDR\` — Data Plane \`host:port\` (локально: \`${localProxyBind}\`, в Docker: \`proxy-manager:${proxyPort}\` или \`host.docker.internal:${proxyPort}\`).
- \`PROXY_MANAGER_PROJECT\` — \`slug\` этого проекта (латиница/цифры/\`-\`/\`_\`, выбери по имени репозитория).
- \`PROXY_MANAGER_API_KEY\` — опционально на будущее: если не пуст, передавать заголовок \`Authorization: Bearer \${PROXY_MANAGER_API_KEY}\` во всех запросах к Control Plane.
- **ВАЖНО про Docker и URL слота:** ручка \`/api/v1/slots/ensure\` возвращает \`http_proxy_url\` и \`socks5_proxy_url\` с хостом, на котором слушает сам \`proxy-manager\` (обычно \`127.0.0.1:${proxyPort}\`). Поэтому **всегда извлекай \`username\` (\`slot_id\`) и \`password\` (\`slot_token\`) из ответа и подставляй \`PROXY_MANAGER_PROXY_ADDR\`** при сборке итогового прокси-URL.
- **ВАЖНО:** HTTP-клиент для запросов к самому \`PROXY_MANAGER_API_URL\` создавай **строго без прокси** (\`trust_env=False\` / \`.no_proxy()\`), чтобы не зациклиться.
- Healthcheck при старте: \`GET {PROXY_MANAGER_API_URL}/healthz\` → \`{"status": "ok", ...}\`.

## 3. Точный контракт REST API \`proxy-manager\`

### 3.1. Регистрация проекта (один раз при старте, если проекта ещё нет)
Проверь \`GET /api/v1/projects\`. Если \`slug\` отсутствует — создай:
\`POST /api/v1/projects\`
\`\`\`json
{
  "slug": "<project_slug>",
  "name": "<Человекочитаемое имя проекта>",
  "declared_domains": ["<все основные домены, куда ходят клиенты этого проекта>"],
  "exclusive_domains": ["<домены, где 2 аккаунта на одном IP недопустимы>"],
  "default_max_accounts_per_proxy": 1,
  "allow_direct_credentials": false
}
\`\`\`
- При одновременном старте нескольких воркеров \`409 Conflict\` трактуй как «проект уже создан, всё ок».

### 3.2. Получение/создание липкого слота (идемпотентно по \`(project, external_identity_id)\`)
\`POST /api/v1/slots/ensure\`
\`\`\`json
{
  "project": "<project_slug>",
  "external_identity_id": "<уникальный id аккаунта/воркера>",
  "label": "<читаемое имя для UI>",
  "required_tags": [],
  "target_domains": [],
  "isolation_mode": "shared_by_domain",
  "failover_mode": "per_domain",
  "max_accounts_per_proxy_override": null,
  "pinned": false
}
\`\`\`
Ответ \`200 OK\`:
\`\`\`json
{
  "slot": {
    "id": "s_...",
    "project_slug": "<project_slug>",
    "external_identity_id": "acc:1",
    "primary_proxy_id": "prx_...",
    "primary_exit_ip": "1.2.3.4",
    "http_proxy_url": "http://s_...:<token>@127.0.0.1:${proxyPort}",
    "socks5_proxy_url": "socks5://s_...:<token>@127.0.0.1:${proxyPort}",
    "domain_overrides": []
  }
}
\`\`\`
- **Важно про \`slot_token\`:** повторный вызов \`POST /api/v1/slots/ensure\` с теми же \`(project, external_identity_id)\` **всегда возвращает тот же самый действующий \`slot_token\`** (он зашифрован на стороне \`proxy-manager\`). Поэтому проекту **не нужно** сохранять \`slot_token\` в своей БД — достаточно вызывать \`ensure_slot\` на старте и держать в памяти.
- \`required_tags\`: оставь \`[]\` (брать из всех доступных прокси) или передавай опционально через env \`PROXY_MANAGER_TAGS\` (список тегов в сервисе: \`GET /api/v1/tags\`).
- \`isolation_mode\`: \`"shared_by_domain"\` (по умолчанию) или \`"exclusive_proxy"\`.
- \`failover_mode\`: \`"per_domain"\` (при бане домена A переключается только домен A, остальные домены и MTProto остаются на старом IP) или \`"whole_slot"\`.
- Если \`primary_proxy_id == null\` — свободных прокси под лимиты нет; обработай это явной ошибкой.

### 3.3. Программный Hot-Swap слота (если нужно форсированно сменить IP из кода)
\`POST /api/v1/slots/{slot_id}/swap\`
\`\`\`json
{ "target_proxy_id": null, "reason": "bot_requested_swap", "cancel_active_tunnels": true }
\`\`\`

### 3.4. Удаление слота (при удалении аккаунта)
\`DELETE /api/v1/slots/{slot_id}\`

## 4. Правила подключения клиентов (примени то, что реально есть в проекте)
- **HTTP / HTTPS / снайперы (\`curl_cffi\`, \`httpx\`, \`aiohttp\`, \`reqwest\`):** используй \`http://<slot_id>:<slot_token>@{PROXY_MANAGER_PROXY_ADDR}\` (HTTP CONNECT — 1 локальный RTT вместо 2 у SOCKS5, TLS-отпечаток не меняется).
- **Keep-alive и Hot-Swap:** когда \`proxy-manager\` рвёт активный туннель при Hot-Swap, первый запрос по уже открытому \`keep-alive\` сокету может получить \`ProxyError\` / \`ConnectionResetError\`. Допускается **1 автоматический retry строго для идемпотентных \`GET\`/\`HEAD\` запросов** (новый коннект сразу пойдёт через новый прокси); **мутирующие запросы (\`POST\`/\`PUT\`/\`DELETE\`, покупки, переводы и т.п.) никогда не ретраить вслепую**.
- **Telegram MTProto (\`kurigram\`, \`pyrogram\`, \`telethon\`):** используй \`socks5\` на тот же \`PROXY_MANAGER_PROXY_ADDR\` с \`username = slot_id\`, \`password = slot_token\`.
- **WebSocket (WSS):** работает поверх того же \`HTTP CONNECT\` / \`SOCKS5\`; при разрыве туннеля во время Hot-Swap штатный reconnect сам подключится через новый прокси.
- **Безопасность логов:** никогда не логируй \`slot_token\` целиком — в логах пиши только \`slot_id\`.
${telemetryBlock}${migrationBlock}
## План твоих действий
1. **Проаудируй проект:** найди все клиенты, целевые домены, аккаунты и конфиги деплоя (локально / Docker). Кратко покажи план (выбранный \`slug\`, \`declared_domains\`, \`exclusive_domains\`, формат \`external_identity_id\`, список файлов).
2. **Реализуй \`ProxyManagerClient\`** (без прокси на самом клиенте, с \`ensure_project\`, \`ensure_slot\`, \`swap_slot\`, \`delete_slot\`, подстановкой \`PROXY_MANAGER_PROXY_ADDR\`${includeTelemetry ? ' и фоновым батчером L7-телеметрии' : ''}).
3. **Подключи клиенты проекта** через слоты \`proxy-manager\`, гарантируй отсутствие утечек токенов в логи и корректный reconnect при Hot-Swap.
4. **Проверь работу:** прогони тесты и, если \`proxy-manager\` запущен локально (\`${localUiUrl}/healthz\`), проверь создание проекта/слота и тестовый запрос через слот.`;
  }, [includeTelemetry, includeMigration, apiPort, localProxyBind, localUiUrl, proxyPort]);

  const handleCopy = async () => {
    await navigator.clipboard.writeText(promptText);
    setCopied(true);
    onToast('Промпт скопирован — вставь его в чат проекта');
    setTimeout(() => setCopied(false), 2000);
  };

  return (
    <>
      <header className="command-bar">
        <div className="command-left">
          <span className="page-title">Интеграция</span>
          <span className="muted" style={{ fontSize: 12 }}>
            Скопируй промпт и вставь в чат проекта — агент сам разберёт код и подключит proxy-manager
          </span>
        </div>
      </header>

      <div className="scroll-pane">
        <section className="surface-card">
          <div className="surface-card-head">
            <div className="row-flex" style={{ gap: 8 }}>
              <Terminal size={13} className="sec" />
              <strong style={{ fontSize: 12.5 }}>Промпт для ИИ-агента</strong>
              <span className="mono muted" style={{ fontSize: 11 }}>
                {promptText.length} симв.
              </span>
            </div>
            <button type="button" className="btn btn-xs btn-primary" onClick={handleCopy}>
              {copied ? <Check size={11} /> : <Copy size={11} />}{' '}
              {copied ? 'Скопировано' : 'Копировать промпт'}
            </button>
          </div>
          <div className="surface-card-body" style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
            <div className="row-flex" style={{ gap: 18 }}>
              <label style={{ display: 'flex', alignItems: 'center', gap: 7, fontSize: 12, cursor: 'pointer' }}>
                <input
                  type="checkbox"
                  checked={includeTelemetry}
                  onChange={(e) => setIncludeTelemetry(e.target.checked)}
                />
                <span>Фоновая L7-телеметрия (403/429 → пер-доменный бан и авто-failover)</span>
              </label>
              <label style={{ display: 'flex', alignItems: 'center', gap: 7, fontSize: 12, cursor: 'pointer' }}>
                <input
                  type="checkbox"
                  checked={includeMigration}
                  onChange={(e) => setIncludeMigration(e.target.checked)}
                />
                <span>Миграция со старых сырых прокси (убрать хранение паролей)</span>
              </label>
            </div>

            <pre
              className="code-block"
              style={{
                whiteSpace: 'pre-wrap',
                wordBreak: 'break-word',
                lineHeight: 1.55,
                userSelect: 'text',
              }}
            >
              {promptText}
            </pre>
          </div>
        </section>
      </div>
    </>
  );
}
