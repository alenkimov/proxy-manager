import { useMemo, useState } from 'react';
import { Check, Copy, RotateCcw, Terminal } from 'lucide-react';
import type { ProjectView, SummaryResponse } from '../types';

interface Props {
  summary: SummaryResponse | null;
  projects: ProjectView[];
  availableTags: string[];
  onToast: (msg: string) => void;
}

type DeployMode = 'local' | 'docker_net' | 'docker_host';
type ClientKind = 'curl_cffi' | 'httpx' | 'mtproto' | 'reqwest' | 'websocket';

const CLIENT_OPTIONS: { id: ClientKind; label: string }[] = [
  { id: 'curl_cffi', label: 'curl_cffi (Python)' },
  { id: 'httpx', label: 'httpx / aiohttp' },
  { id: 'mtproto', label: 'kurigram / pyrogram (MTProto)' },
  { id: 'reqwest', label: 'reqwest (Rust)' },
  { id: 'websocket', label: 'WebSocket' },
];

export function IntegrationView({ summary, projects, availableTags, onToast }: Props) {
  const [projectSlug, setProjectSlug] = useState('');
  const [deployMode, setDeployMode] = useState<DeployMode>('local');
  const [selectedClients, setSelectedClients] = useState<Set<ClientKind>>(
    () => new Set<ClientKind>(['curl_cffi', 'httpx', 'mtproto'])
  );
  const [selectedTags, setSelectedTags] = useState<Set<string>>(() => new Set());
  const [includeMigration, setIncludeMigration] = useState(true);
  const [includeTelemetry, setIncludeTelemetry] = useState(true);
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

  const toggleClient = (c: ClientKind) => {
    setSelectedClients((prev) => {
      const next = new Set(prev);
      if (next.has(c)) {
        if (next.size > 1) next.delete(c);
      } else {
        next.add(c);
      }
      return next;
    });
  };

  const toggleTag = (t: string) => {
    setSelectedTags((prev) => {
      const next = new Set(prev);
      if (next.has(t)) next.delete(t);
      else next.add(t);
      return next;
    });
  };

  const promptText = useMemo(() => {
    const slug = projectSlug.trim() || '<project_slug>';
    const apiBase =
      deployMode === 'local'
        ? `http://127.0.0.1:${apiPort}`
        : deployMode === 'docker_net'
        ? `http://proxy-manager:${apiPort}`
        : `http://host.docker.internal:${apiPort}`;
    const proxyHostPort =
      deployMode === 'local'
        ? localProxyBind
        : deployMode === 'docker_net'
        ? `proxy-manager:${proxyPort}`
        : `host.docker.internal:${proxyPort}`;
    const [proxyHostOnly, proxyPortOnly] = proxyHostPort.split(':');

    const tagsArr = Array.from(selectedTags);
    const tagsJson = JSON.stringify(tagsArr);
    const clientsList = CLIENT_OPTIONS.filter((c) => selectedClients.has(c.id))
      .map((c) => c.label)
      .join(', ');

    const clientBlocks: string[] = [];

    if (selectedClients.has('curl_cffi')) {
      clientBlocks.push(
        `### Python \`curl_cffi\` (снайперы / Cloudflare — ОБЯЗАТЕЛЬНО HTTP CONNECT)\n` +
          `- Используй \`http://<slot_id>:<slot_token>@${proxyHostPort}\` (1 локальный TCP RTT вместо 2 у SOCKS5).\n` +
          `- \`proxy-manager\` НЕ делает TLS MITM (чистый L4 TCP passthrough) — JA3/JA4 и HTTP/2-отпечаток \`impersonate=...\` не нарушаются.\n` +
          `- Пример:\n` +
          `\`\`\`python\n` +
          `proxy_url = build_slot_proxy_url(slot, scheme="http")  # http://<slot_id>:<slot_token>@${proxyHostPort}\n` +
          `resp = await session.get(url, proxy=proxy_url)\n` +
          `\`\`\``
      );
    }

    if (selectedClients.has('mtproto')) {
      clientBlocks.push(
        `### Telegram MTProto (\`kurigram\` / \`pyrogram\` / \`telethon\`)\n` +
          `- Используй \`socks5\` на тот же порт \`${proxyHostPort}\` с \`username = slot["id"]\` и \`password = slot_token\`.\n` +
          `- Реальные пароли апстрим-прокси никогда не попадают в память и INFO-логи MTProto-клиента.\n` +
          `- Пример:\n` +
          `\`\`\`python\n` +
          `proxy = {\n` +
          `    "scheme": "socks5",\n` +
          `    "hostname": "${proxyHostOnly}",\n` +
          `    "port": ${proxyPortOnly || '1080'},\n` +
          `    "username": slot_id,\n` +
          `    "password": slot_token,\n` +
          `}\n` +
          `\`\`\``
      );
    }

    if (selectedClients.has('httpx')) {
      clientBlocks.push(
        `### Python \`httpx\` / \`aiohttp\`\n` +
          `- Передавай \`http://<slot_id>:<slot_token>@${proxyHostPort}\` (поддерживает HTTP/HTTPS через CONNECT).\n` +
          `- Клиент \`proxy-manager\` для Control Plane (\`${apiBase}/api/v1/...\`) ОБЯЗАТЕЛЬНО создавай с \`trust_env=False\` / без прокси, чтобы вызовы самого менеджера никогда не зациклились через прокси.`
      );
    }

    if (selectedClients.has('reqwest')) {
      clientBlocks.push(
        `### Rust \`reqwest\`\n` +
          `- Для Data Plane: \`reqwest::Proxy::all(format!("http://{slot_id}:{slot_token}@${proxyHostPort}"))\`.\n` +
          `- Для Control Plane API (\`${apiBase}\`): обязательно \`.no_proxy()\`.`
      );
    }

    if (selectedClients.has('websocket')) {
      clientBlocks.push(
        `### WebSocket (WSS)\n` +
          `- Подключайся через тот же \`HTTP CONNECT\` или \`SOCKS5\` слота (\`${proxyHostPort}\`) — Data Plane прозрачно пробрасывает долгоживущие TCP-туннели.\n` +
          `- При 1-Click Hot-Swap в UI \`proxy-manager\` принудительно рвёт старый туннель: штатный reconnect WebSocket автоматически поднимется уже через новый прокси под тем же \`slot_id:slot_token\`.`
      );
    }

    const dockerNotes =
      deployMode === 'local'
        ? `- Адреса задаются через env-переменные (с дефолтами для локальной работы):\n` +
          `  - \`PROXY_MANAGER_API_URL=${apiBase}\`\n` +
          `  - \`PROXY_MANAGER_PROXY_ADDR=${proxyHostPort}\`\n` +
          `  - \`PROXY_MANAGER_PROJECT=${slug}\``
        : `- Проект работает в Docker, а \`proxy-manager\` доступен по адресу \`${apiBase}\` (Control Plane) и \`${proxyHostPort}\` (Data Plane).\n` +
          `- **ВАЖНО про URL слота:** ручка \`/api/v1/slots/ensure\` возвращает \`http_proxy_url\` и \`socks5_proxy_url\` с хостом, на котором слушает сам \`proxy-manager\` (часто \`127.0.0.1:1080\`). Поэтому ОБЯЗАТЕЛЬНО парси \`username\` (\`slot_id\`) и \`password\` (\`slot_token\`) из ответа (или собирай URL сам), подставляя хост:порт из env \`PROXY_MANAGER_PROXY_ADDR=${proxyHostPort}\`!\n` +
          `- Env-переменные:\n` +
          `  - \`PROXY_MANAGER_API_URL=${apiBase}\`\n` +
          `  - \`PROXY_MANAGER_PROXY_ADDR=${proxyHostPort}\`\n` +
          `  - \`PROXY_MANAGER_PROJECT=${slug}\`` +
          (deployMode === 'docker_host'
            ? `\n  - В \`docker-compose.yml\` проекта проверь наличие \`extra_hosts: ["host.docker.internal:host-gateway"]\` (для Linux-хоста).`
            : `\n  - В \`docker-compose.yml\` подключи сервис к общей сети с контейнером \`proxy-manager\`.`);

    const telemetryBlock = includeTelemetry
      ? `\n## 5. Фоновая L7-телеметрия (КРИТИЧНО для пер-доменных банов и авто-failover)\n` +
        `\`proxy-manager\` работает на L4 без расшифровки TLS, поэтому он сам ловит TCP-ошибки/таймауты/402, но **не видит HTTP 403/429 от целевого сайта**.\n` +
        `Реализуй легковесный фоновый буфер (очередь в памяти + flush раз в 1–2 сек или при накоплении 20 событий), который **строго ВНЕ горячего пути запросов** (fire-and-forget, не блокируя снайпер/бота и молча глотая ошибки доставки) шлёт батчи в \`POST ${apiBase}/api/v1/telemetry/events\`:\n` +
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
        `- Шли статусы \`200..399\` (сбрасывает fail_streak и обновляет EWMA latency для ранжирования), \`402\`, \`403\` (3 подряд → пер-доменный бан на 15 мин + автоматический \`slot_domain_override\` на резервный прокси ТОЛЬКО для этого домена!), \`429\` (5 подряд → бан на 10 мин).\n` +
        `- История бизнес-запросов остаётся в БД самого проекта как раньше (просто при желании можно логировать \`slot_id\` вместо сырого IP/прокси).\n`
      : '';

    const migrationBlock = includeMigration
      ? `\n## 6. Миграция со старой схемы прокси (Vault-граница и чистота кода)\n` +
        `1. Сначала полностью проаудируй проект: найди все места, где хранятся/читаются сырые прокси (\`host:port:user:pass\`), таблицы прокси в БД, ручные пулы, чекеры и ретраи.\n` +
        `2. Переведи аккаунты/воркеры на хранение/кэширование **только \`slot_id\`** (или получение слота на старте через \`ensure_slot\`) вместо сырых паролей прокси.\n` +
        `3. **Не удаляй старые таблицы/миграции БД разрушительно** без бэкапа — сначала безопасно переключи код на \`proxy-manager\` (с флагом/проверкой \`PROXY_MANAGER_API_URL\`), а старый мёртвый код чекеров/ротаторов прокси аккуратно вычисти.\n` +
        `4. **Безопасность логов:** реальные пароли апстрим-прокси теперь вообще отсутствуют в этом проекте. Дополнительно маскируй \`slot_token\` в логах и трейсах (логируй только \`slot_id\`).\n`
      : '';

    return `# Задача: интегрировать внешний сервис \`proxy-manager\` в этот проект

Переведи работу с прокси в этом проекте на наш отдельный централизованный прокси-сервис **\`proxy-manager\`**.

## 1. Архитектура \`proxy-manager\` (как это устроено)
- **Data Plane (\`${proxyHostPort}\`):** единый локальный порт, одновременно принимающий \`HTTP CONNECT\` и \`SOCKS5\` (RFC 1928/1929). Чистый L4 TCP passthrough без терминации TLS (~33 µs оверхед).
- **Control Plane REST API (\`${apiBase}/api/v1\`):** управление проектами, липкими слотами (\`1..N\` аккаунтов на прокси), пер-доменными банами и телеметрией.
- **Ключевая концепция — «липкий слот» (Slot):**
  - Каждый аккаунт / воркер проекта идентифицируется строкой \`external_identity_id\` (например \`tg:<user_id>\`, \`acc:<id>\`, \`worker:1\`).
  - Проект **никогда не получает сырые пароли апстрим-прокси** (Vault-граница). Вместо этого проект вызывает идемпотентный \`POST /api/v1/slots/ensure\` и получает постоянный прокси-URL с кредами слота: \`<slot_id>:<slot_token>@${proxyHostPort}\`.
  - **Горячая замена без рестарта:** если прокси сдох или оператор нажал Hot-Swap в UI, \`proxy-manager\` мгновенно переключает слот на резервный прокси и закрывает старые TCP-туннели. Следующий коннект с тем же \`slot_id:slot_token\` пойдёт уже через новый прокси — **перезапускать бота и обновлять конфиг не нужно**!
  - **Pre-flight Failover:** если апстрим не отвечает или вернул \`402/407\` до \`200 Connection Established\`, Data Plane сам прозрачно перебирает резерв до ответа клиенту.
  - **Межпроектное переиспользование:** один прокси безопасно делится между разными проектами, если у них не пересекаются целевые домены; эксклюзивные домены (\`exclusive_domains\`) защищены от коллизий.

## 2. Подключение и конфигурация среды
${dockerNotes}
- Проверка доступности при старте: \`GET ${apiBase}/healthz\` → \`{"status": "ok", ...}\`.

## 3. Точный контракт REST API \`proxy-manager\`

### 3.1. Регистрация проекта (вызвать один раз при старте, если проекта ещё нет)
Сначала проверь \`GET ${apiBase}/api/v1/projects\`. Если \`slug == "${slug}"\` отсутствует — создай:
\`POST ${apiBase}/api/v1/projects\`
\`\`\`json
{
  "slug": "${slug}",
  "name": "Человекочитаемое имя проекта",
  "declared_domains": ["<все основные домены, куда ходит этот проект>"],
  "exclusive_domains": ["<домены, где 2 аккаунта на одном IP недопустимы>"],
  "default_max_accounts_per_proxy": 1,
  "allow_direct_credentials": false
}
\`\`\`
> Посмотри в коде проекта, на какие реальные домены ходят клиенты, и заполни \`declared_domains\` и \`exclusive_domains\` автоматически на основе анализа кода!

### 3.2. Получение/создание липкого слота (идемпотентно)
\`POST ${apiBase}/api/v1/slots/ensure\`
\`\`\`json
{
  "project": "${slug}",
  "external_identity_id": "<уникальный id аккаунта/воркера, например acc:42>",
  "label": "<читаемое имя для UI>",
  "required_tags": ${tagsJson},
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
    "project_slug": "${slug}",
    "external_identity_id": "acc:42",
    "primary_proxy_id": "prx_...",
    "primary_exit_ip": "1.2.3.4",
    "http_proxy_url": "http://s_...:<token>@127.0.0.1:1080",
    "socks5_proxy_url": "socks5://s_...:<token>@127.0.0.1:1080",
    "domain_overrides": []
  }
}
\`\`\`
- Повторный вызов с теми же \`(project, external_identity_id)\` всегда возвращает существующий слот (создавать заново не будет).
- \`isolation_mode\`: \`"shared_by_domain"\` (по умолчанию — можно делить прокси с другими проектами на разных доменах) или \`"exclusive_proxy"\` (прокси строго только под этот слот).
- \`failover_mode\`: \`"per_domain"\` (при бане домена A на резерв уходит только домен A, остальные домены остаются на старом IP!) или \`"whole_slot"\`.
- Если у слота \`primary_proxy_id == null\` — значит в пуле нет свободных/подходящих прокси под \`required_tags\` и лимиты; обработай это понятной ошибкой/алертом.

### 3.3. Программный Hot-Swap слота (если нужно форсированно сменить IP из кода)
\`POST ${apiBase}/api/v1/slots/{slot_id}/swap\`
\`\`\`json
{
  "target_proxy_id": null,
  "reason": "bot_requested_swap",
  "cancel_active_tunnels": true
}
\`\`\`

### 3.4. Удаление слота (когда аккаунт удалён из проекта)
\`DELETE ${apiBase}/api/v1/slots/{slot_id}\`

## 4. Как подключить клиенты (${clientsList})
${clientBlocks.join('\n\n')}
${telemetryBlock}${migrationBlock}
## План твоих действий (сделай шаг за шагом)
1. **Аудит кодовой базы:** найди все места использования прокси, аккаунтов, доменов и клиентов в этом проекте. Покажи краткий план интеграции (какие домены попадут в \`declared_domains\` / \`exclusive_domains\`, какой формат \`external_identity_id\` выбран, какие файлы поменяются).
2. **Реализуй клиент-обёртку \`ProxyManagerClient\`** (без прокси на самом клиенте, с \`ensure_project\`, \`ensure_slot\`, \`swap_slot\`, \`delete_slot\`, сборкой URL с учётом \`PROXY_MANAGER_PROXY_ADDR\`${includeTelemetry ? ' и фоновым батчером телеметрии' : ''}).
3. **Подключи все клиенты проекта** через слоты \`proxy-manager\`, гарантируй отсутствие утечек токенов в логи и корректный переконнект при разрыве туннеля во время Hot-Swap.
4. **Проверь работу:** прогони тесты проекта и, если \`proxy-manager\` доступен локально (\`${apiBase}/healthz\`), проверь end-to-end создание проекта/слота и тестовый запрос через слот.`;
  }, [
    projectSlug,
    deployMode,
    selectedClients,
    selectedTags,
    includeMigration,
    includeTelemetry,
    apiPort,
    localProxyBind,
    proxyPort,
  ]);

  const handleCopy = async () => {
    await navigator.clipboard.writeText(promptText);
    setCopied(true);
    onToast('Промпт скопирован — вставь его в чат проекта');
    setTimeout(() => setCopied(false), 2000);
  };

  const resetDefaults = () => {
    setProjectSlug('');
    setDeployMode('local');
    setSelectedClients(new Set<ClientKind>(['curl_cffi', 'httpx', 'mtproto']));
    setSelectedTags(new Set());
    setIncludeMigration(true);
    setIncludeTelemetry(true);
  };

  return (
    <>
      <header className="command-bar">
        <div className="command-left">
          <span className="page-title">Интеграция (промпт для ИИ)</span>
          <span className="mono muted" style={{ fontSize: 11.5 }}>
            {promptText.length} симв.
          </span>
        </div>
        <div className="command-right">
          <button type="button" className="btn" onClick={resetDefaults} title="Сбросить настройки">
            <RotateCcw size={13} /> Сброс
          </button>
          <button type="button" className="btn btn-primary" onClick={handleCopy}>
            {copied ? <Check size={13} /> : <Copy size={13} />}{' '}
            {copied ? 'Скопировано' : 'Копировать промпт'}
          </button>
        </div>
      </header>

      <div className="scroll-pane">
        {/* Compact Prompt Customizer */}
        <section className="surface-card">
          <div className="surface-card-head">
            <div className="row-flex" style={{ gap: 8 }}>
              <Terminal size={13} className="sec" />
              <strong style={{ fontSize: 12.5 }}>Параметры генерации (опционально)</strong>
            </div>
            <span className="muted" style={{ fontSize: 11.5 }}>
              Можно ничего не менять — просто жми «Копировать промпт» и вставляй в чат проекта
            </span>
          </div>
          <div className="surface-card-body" style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
            <div className="form-grid" style={{ gridTemplateColumns: '1fr 1fr' }}>
              <div className="field">
                <label>Slug проекта (если оставить пустым — агент определит сам)</label>
                <input
                  className="input mono"
                  placeholder="например, sniper-bot"
                  value={projectSlug}
                  onChange={(e) => setProjectSlug(e.target.value)}
                />
                {projects.filter((p) => p.slug !== 'default').length > 0 && (
                  <div className="row-flex" style={{ gap: 4, marginTop: 4 }}>
                    {projects
                      .filter((p) => p.slug !== 'default')
                      .map((p) => (
                        <button
                          key={p.id}
                          type="button"
                          className={`btn btn-xs mono ${projectSlug === p.slug ? 'btn-primary' : ''}`}
                          onClick={() => setProjectSlug(projectSlug === p.slug ? '' : p.slug)}
                        >
                          {p.slug}
                        </button>
                      ))}
                  </div>
                )}
              </div>

              <div className="field">
                <label>Как запускается проект</label>
                <div className="segmented" style={{ width: 'fit-content' }}>
                  {(
                    [
                      ['local', 'Локально (127.0.0.1)'],
                      ['docker_net', 'Docker (сеть)'],
                      ['docker_host', 'Docker (host)'],
                    ] as const
                  ).map(([mode, lbl]) => (
                    <button
                      key={mode}
                      type="button"
                      className={`seg-btn ${deployMode === mode ? 'active' : ''}`}
                      onClick={() => setDeployMode(mode)}
                    >
                      {lbl}
                    </button>
                  ))}
                </div>
              </div>
            </div>

            <div className="field">
              <label>Клиенты в проекте</label>
              <div className="row-flex" style={{ gap: 6 }}>
                {CLIENT_OPTIONS.map((opt) => {
                  const active = selectedClients.has(opt.id);
                  return (
                    <button
                      key={opt.id}
                      type="button"
                      className={`btn btn-xs ${active ? 'btn-primary' : ''}`}
                      onClick={() => toggleClient(opt.id)}
                    >
                      {opt.label}
                    </button>
                  );
                })}
              </div>
            </div>

            {availableTags.length > 0 && (
              <div className="field">
                <label>Теги пула по умолчанию (`required_tags`)</label>
                <div className="row-flex" style={{ gap: 6 }}>
                  {availableTags.map((tag) => {
                    const active = selectedTags.has(tag);
                    return (
                      <button
                        key={tag}
                        type="button"
                        className={`btn btn-xs mono ${active ? 'btn-primary' : ''}`}
                        onClick={() => toggleTag(tag)}
                      >
                        #{tag}
                      </button>
                    );
                  })}
                </div>
              </div>
            )}

            <div className="row-flex" style={{ gap: 18 }}>
              <label style={{ display: 'flex', alignItems: 'center', gap: 7, fontSize: 12 }}>
                <input
                  type="checkbox"
                  checked={includeTelemetry}
                  onChange={(e) => setIncludeTelemetry(e.target.checked)}
                />
                <span>Фоновая L7-телеметрия (403/429 → пер-доменный бан и авто-failover)</span>
              </label>
              <label style={{ display: 'flex', alignItems: 'center', gap: 7, fontSize: 12 }}>
                <input
                  type="checkbox"
                  checked={includeMigration}
                  onChange={(e) => setIncludeMigration(e.target.checked)}
                />
                <span>Миграция со старых сырых прокси (убрать хранение паролей)</span>
              </label>
            </div>
          </div>
        </section>

        {/* Ready-to-paste AI Prompt */}
        <section className="surface-card">
          <div className="surface-card-head">
            <strong style={{ fontSize: 12.5 }}>Готовый промпт для ИИ-агента</strong>
            <button type="button" className="btn btn-xs btn-primary" onClick={handleCopy}>
              {copied ? <Check size={11} /> : <Copy size={11} />}{' '}
              {copied ? 'Скопировано' : 'Копировать промпт'}
            </button>
          </div>
          <div className="surface-card-body">
            <pre
              className="code-block"
              style={{
                whiteSpace: 'pre-wrap',
                wordBreak: 'break-word',
                maxHeight: '58vh',
                overflow: 'auto',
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
