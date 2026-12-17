import { useState } from 'react';
import { ArrowLeftRight, Copy, FolderPlus, Plus, Trash2 } from 'lucide-react';
import { api } from '../api';
import type { FailoverMode, IsolationMode, ProjectView, ProxyView, SlotView } from '../types';
import { ModalDialog } from './ModalDialog';

interface Props {
  projects: ProjectView[];
  slots: SlotView[];
  proxies: ProxyView[];
  onRefresh: () => void;
  onToast: (msg: string) => void;
}

export function SlotsView({ projects, slots, proxies, onRefresh, onToast }: Props) {
  const [projModal, setProjModal] = useState(false);
  const [slug, setSlug] = useState('bot-alpha');
  const [name, setName] = useState('Bot Alpha');
  const [declared, setDeclared] = useState('api.example.com, shop.example.org, telegram-mtproto');
  const [exclusive, setExclusive] = useState('shop.example.org');
  const [defaultLimit, setDefaultLimit] = useState(1);

  const [slotModal, setSlotModal] = useState(false);
  const [slotProject, setSlotProject] = useState(projects[0]?.slug ?? 'default');
  const [extId, setExtId] = useState('tg:789012345');
  const [slotLabel, setSlotLabel] = useState('TG Sniper #1');
  const [slotTags, setSlotTags] = useState('');
  const [slotDomains, setSlotDomains] = useState('');
  const [isolation, setIsolation] = useState<IsolationMode>('shared_by_domain');
  const [failover, setFailover] = useState<FailoverMode>('per_domain');
  const [limitOverride, setLimitOverride] = useState('');

  const createProject = async () => {
    try {
      await api.createProject({
        slug: slug.trim(),
        name: name.trim() || slug.trim(),
        declared_domains: splitList(declared),
        exclusive_domains: splitList(exclusive),
        default_max_accounts_per_proxy: defaultLimit,
      });
      onToast(`Проект ${slug} создан`);
      setProjModal(false);
      onRefresh();
    } catch (e) {
      onToast(`Ошибка: ${(e as Error).message}`);
    }
  };

  const createSlot = async () => {
    try {
      const ov = parseInt(limitOverride, 10);
      const res = await api.ensureSlot({
        project: slotProject,
        external_identity_id: extId.trim(),
        label: slotLabel.trim() || extId.trim(),
        required_tags: splitList(slotTags),
        target_domains: splitList(slotDomains),
        isolation_mode: isolation,
        failover_mode: failover,
        max_accounts_per_proxy_override: Number.isFinite(ov) && ov > 0 ? ov : null,
      });
      onToast(`Слот ${res.slot.id} создан`);
      setSlotModal(false);
      onRefresh();
    } catch (e) {
      onToast(`Ошибка: ${(e as Error).message}`);
    }
  };

  return (
    <>
      <header className="command-bar">
        <div className="command-left">
          <span className="page-title">Слоты и проекты</span>
          <span className="muted" style={{ fontSize: 12 }}>
            {projects.length} проектов · {slots.length} слотов
          </span>
        </div>
        <div className="command-right">
          <button type="button" className="btn" onClick={() => setProjModal(true)}>
            <FolderPlus size={13} /> Новый проект
          </button>
          <button
            type="button"
            className="btn btn-primary"
            onClick={() => {
              setSlotProject(projects[0]?.slug ?? 'default');
              setSlotModal(true);
            }}
          >
            <Plus size={14} /> Создать слот
          </button>
        </div>
      </header>

      <div className="scroll-pane">
        <section className="surface-card">
          <div className="surface-card-head">
            <strong style={{ fontSize: 12.5 }}>Проекты и правила анти-коллизии</strong>
          </div>
          <div style={{ overflowX: 'auto' }}>
            <table className="data-grid">
              <thead>
                <tr>
                  <th>Slug</th>
                  <th>Название</th>
                  <th>Целевые домены</th>
                  <th>Эксклюзивные домены</th>
                  <th>Лимит (1..N)</th>
                  <th>Слотов</th>
                </tr>
              </thead>
              <tbody>
                {projects.map((p) => (
                  <tr key={p.id} style={{ cursor: 'default' }}>
                    <td className="mono">{p.slug}</td>
                    <td>{p.name}</td>
                    <td>
                      <div className="row-flex">
                        {p.declared_domains.length === 0 ? (
                          <span className="muted">любые</span>
                        ) : (
                          p.declared_domains.map((d) => (
                            <span key={d} className="pill">
                              {d}
                            </span>
                          ))
                        )}
                      </div>
                    </td>
                    <td>
                      <div className="row-flex">
                        {p.exclusive_domains.length === 0 ? (
                          <span className="muted">—</span>
                        ) : (
                          p.exclusive_domains.map((d) => (
                            <span key={d} className="pill pill-amber">
                              {d}
                            </span>
                          ))
                        )}
                      </div>
                    </td>
                    <td className="mono">{p.default_max_accounts_per_proxy}</td>
                    <td className="mono">{p.active_slots_count}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </section>

        <section className="surface-card">
          <div className="surface-card-head">
            <strong style={{ fontSize: 12.5 }}>Матрица слотов аккаунтов</strong>
          </div>
          {slots.length === 0 ? (
            <div className="empty-state" style={{ padding: 36 }}>
              <div>Слотов пока нет</div>
              <div style={{ fontSize: 12 }}>
                Создай слот для <code>tg:100001</code> или <code>acct:44</code> — сервис сам подберёт
                прокси без коллизий и выдаст локальный URL.
              </div>
            </div>
          ) : (
            <div style={{ overflowX: 'auto' }}>
              <table className="data-grid">
                <thead>
                  <tr>
                    <th>Проект</th>
                    <th>Идентичность</th>
                    <th>Primary Прокси</th>
                    <th>Overrides</th>
                    <th>Домены / Теги</th>
                    <th>Подключение</th>
                    <th style={{ width: 76 }}></th>
                  </tr>
                </thead>
                <tbody>
                  {slots.map((s) => (
                    <tr key={s.id} style={{ cursor: 'default' }}>
                      <td>
                        <span className="pill pill-blue">{s.project_slug}</span>
                      </td>
                      <td>
                        <div style={{ fontWeight: 500 }}>{s.label}</div>
                        <div className="mono muted" style={{ fontSize: 11 }}>
                          {s.external_identity_id}
                        </div>
                      </td>
                      <td>
                        {s.primary_proxy_id ? (
                          <>
                            <div>{s.primary_proxy_label ?? s.primary_proxy_id}</div>
                            <div className="mono muted" style={{ fontSize: 11 }}>
                              {s.primary_exit_ip ?? 'unchecked'}
                            </div>
                          </>
                        ) : (
                          <span className="pill pill-red">Нет прокси</span>
                        )}
                      </td>
                      <td>
                        <div className="row-flex">
                          {s.domain_overrides.length === 0 ? (
                            <span className="muted">—</span>
                          ) : (
                            s.domain_overrides.map((o) => (
                              <span key={o.domain_key} className="pill pill-amber">
                                {o.domain_key}
                              </span>
                            ))
                          )}
                        </div>
                      </td>
                      <td style={{ whiteSpace: 'normal', maxWidth: 220 }}>
                        <div className="row-flex" style={{ gap: 3 }}>
                          {s.target_domains.slice(0, 2).map((d) => (
                            <span key={d} className="pill">
                              {d}
                            </span>
                          ))}
                          {s.target_domains.length > 2 && (
                            <span className="muted" style={{ fontSize: 11 }}>
                              +{s.target_domains.length - 2}
                            </span>
                          )}
                          {s.required_tags.map((t) => (
                            <span key={t} className="pill pill-blue">
                              #{t}
                            </span>
                          ))}
                        </div>
                      </td>
                      <td>
                        <div className="row-flex">
                          <button
                            type="button"
                            className="btn btn-xs"
                            title={s.http_proxy_url}
                            onClick={() => {
                              navigator.clipboard.writeText(s.http_proxy_url);
                              onToast('Скопирован HTTP CONNECT URL (curl_cffi / httpx / reqwest)');
                            }}
                          >
                            <Copy size={11} /> HTTP
                          </button>
                          <button
                            type="button"
                            className="btn btn-xs"
                            title={s.socks5_proxy_url}
                            onClick={() => {
                              navigator.clipboard.writeText(s.socks5_proxy_url);
                              onToast('Скопирован SOCKS5 URL (kurigram / MTProto)');
                            }}
                          >
                            <Copy size={11} /> SOCKS5
                          </button>
                        </div>
                      </td>
                      <td style={{ textAlign: 'right' }}>
                        <div className="row-flex" style={{ justifyContent: 'flex-end', gap: 3 }}>
                          <button
                            type="button"
                            className="btn-icon"
                            title="Hot-Swap на лучший резерв"
                            disabled={proxies.length < 2}
                            onClick={async () => {
                              try {
                                const res = await api.swapSlot(s.id);
                                onToast(
                                  `Слот переключён на ${
                                    res.slot.primary_proxy_label ?? res.slot.primary_proxy_id
                                  }`
                                );
                                onRefresh();
                              } catch (e) {
                                onToast(`Ошибка: ${(e as Error).message}`);
                              }
                            }}
                          >
                            <ArrowLeftRight size={13} />
                          </button>
                          <button
                            type="button"
                            className="btn-icon"
                            title="Удалить слот"
                            onClick={async () => {
                              await api.deleteSlot(s.id);
                              onToast('Слот удалён');
                              onRefresh();
                            }}
                          >
                            <Trash2 size={13} />
                          </button>
                        </div>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </section>
      </div>

      <ModalDialog
        open={projModal}
        title="Создать проект"
        onClose={() => setProjModal(false)}
        footer={
          <>
            <button type="button" className="btn" onClick={() => setProjModal(false)}>
              Отмена
            </button>
            <button type="button" className="btn btn-primary" onClick={createProject}>
              Создать
            </button>
          </>
        }
      >
        <div className="form-grid">
          <div className="field">
            <label>Slug (латиница)</label>
            <input className="input" value={slug} onChange={(e) => setSlug(e.target.value)} />
          </div>
          <div className="field">
            <label>Название</label>
            <input className="input" value={name} onChange={(e) => setName(e.target.value)} />
          </div>
          <div className="field">
            <label>Лимит аккаунтов (1..N)</label>
            <input
              className="input"
              type="number"
              min={1}
              value={defaultLimit}
              onChange={(e) => setDefaultLimit(Number(e.target.value) || 1)}
            />
          </div>
        </div>
        <div className="field">
          <label>Целевые домены проекта</label>
          <input className="input" value={declared} onChange={(e) => setDeclared(e.target.value)} />
        </div>
        <div className="field">
          <label>Эксклюзивные домены (запрет коллизий между проектами)</label>
          <input className="input" value={exclusive} onChange={(e) => setExclusive(e.target.value)} />
        </div>
      </ModalDialog>

      <ModalDialog
        open={slotModal}
        title="Создать слот аккаунта"
        onClose={() => setSlotModal(false)}
        footer={
          <>
            <button type="button" className="btn" onClick={() => setSlotModal(false)}>
              Отмена
            </button>
            <button type="button" className="btn btn-primary" onClick={createSlot}>
              Выделить слот
            </button>
          </>
        }
      >
        <div className="form-grid">
          <div className="field">
            <label>Проект</label>
            <select
              className="select"
              value={slotProject}
              onChange={(e) => setSlotProject(e.target.value)}
            >
              {projects.map((p) => (
                <option key={p.id} value={p.slug}>
                  {p.slug} ({p.name})
                </option>
              ))}
            </select>
          </div>
          <div className="field">
            <label>External Identity ID</label>
            <input
              className="input"
              placeholder="tg:100001 / acct:44"
              value={extId}
              onChange={(e) => setExtId(e.target.value)}
            />
          </div>
          <div className="field">
            <label>Label (для UI)</label>
            <input
              className="input"
              value={slotLabel}
              onChange={(e) => setSlotLabel(e.target.value)}
            />
          </div>
          <div className="field">
            <label>Лимит (override)</label>
            <input
              className="input"
              type="number"
              min={1}
              placeholder="из проекта"
              value={limitOverride}
              onChange={(e) => setLimitOverride(e.target.value)}
            />
          </div>
          <div className="field">
            <label>Изоляция</label>
            <select
              className="select"
              value={isolation}
              onChange={(e) => setIsolation(e.target.value as IsolationMode)}
            >
              <option value="shared_by_domain">shared_by_domain (разные сайты делят IP)</option>
              <option value="exclusive_proxy">exclusive_proxy (весь прокси только слоту)</option>
            </select>
          </div>
          <div className="field">
            <label>Failover при бане</label>
            <select
              className="select"
              value={failover}
              onChange={(e) => setFailover(e.target.value as FailoverMode)}
            >
              <option value="per_domain">per_domain (override только на домене)</option>
              <option value="whole_slot">whole_slot (смена primary IP)</option>
            </select>
          </div>
        </div>
        <div className="field">
          <label>Требуемые теги</label>
          <input
            className="input"
            placeholder="fast-eu"
            value={slotTags}
            onChange={(e) => setSlotTags(e.target.value)}
          />
        </div>
        <div className="field">
          <label>Целевые домены (пусто = из проекта)</label>
          <input
            className="input"
            placeholder="api.example.com, shop.example.org"
            value={slotDomains}
            onChange={(e) => setSlotDomains(e.target.value)}
          />
        </div>
      </ModalDialog>
    </>
  );
}

function splitList(raw: string): string[] {
  return raw
    .split(/[,\s]+/)
    .map((s) => s.trim())
    .filter(Boolean);
}
