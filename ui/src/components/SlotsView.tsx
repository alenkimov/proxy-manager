import { useState } from 'react';
import { ArrowLeftRight, Copy, FolderPlus, Plus, Trash2 } from 'lucide-react';
import { api } from '../api';
import { localizeApiError } from '../i18n/backend';
import { useI18n } from '../i18n/context';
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
  const { t, tp } = useI18n();
  const [projModal, setProjModal] = useState(false);
  const [slug, setSlug] = useState('bot-alpha');
  const [name, setName] = useState('Bot Alpha');
  const [declared, setDeclared] = useState('api.example.com, shop.example.org, telegram-mtproto');
  const [exclusive, setExclusive] = useState('shop.example.org');
  const [defaultLimit, setDefaultLimit] = useState(1);

  const [slotModal, setSlotModal] = useState(false);
  const [slotProject, setSlotProject] = useState(projects[0]?.slug ?? 'default');
  const [extId, setExtId] = useState('tg:789012345');
  const [slotLabel, setSlotLabel] = useState('');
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
      onToast(t('slots.projectCreatedToast', { slug: slug.trim() }));
      setProjModal(false);
      onRefresh();
    } catch (e) {
      onToast(t('common.error', { message: localizeApiError(e, t) }));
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
      onToast(t('slots.slotCreatedToast', { id: res.slot.id }));
      setSlotModal(false);
      onRefresh();
    } catch (e) {
      onToast(t('common.error', { message: localizeApiError(e, t) }));
    }
  };

  return (
    <>
      <header className="command-bar">
        <div className="command-left">
          <span className="page-title">{t('slots.title')}</span>
          <span className="muted" style={{ fontSize: 12 }}>
            {tp('slots.summaryProjects', projects.length)} · {tp('slots.summarySlots', slots.length)}
          </span>
        </div>
        <div className="command-right">
          <button type="button" className="btn" onClick={() => setProjModal(true)}>
            <FolderPlus size={13} /> {t('slots.newProjectBtn')}
          </button>
          <button
            type="button"
            className="btn btn-primary"
            onClick={() => {
              setSlotProject(projects[0]?.slug ?? 'default');
              setSlotModal(true);
            }}
          >
            <Plus size={14} /> {t('slots.createSlotBtn')}
          </button>
        </div>
      </header>

      <div className="scroll-pane">
        <section className="surface-card">
          <div className="surface-card-head">
            <strong style={{ fontSize: 12.5 }}>{t('slots.projectsTitle')}</strong>
          </div>
          <div style={{ overflowX: 'auto' }}>
            <table className="data-grid">
              <thead>
                <tr>
                  <th>{t('slots.colSlug')}</th>
                  <th>{t('slots.colName')}</th>
                  <th>{t('slots.colDeclaredDomains')}</th>
                  <th>{t('slots.colExclusiveDomains')}</th>
                  <th>{t('slots.colLimit')}</th>
                  <th>{t('slots.colSlots')}</th>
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
                          <span className="muted">{t('common.any')}</span>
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
            <strong style={{ fontSize: 12.5 }}>{t('slots.slotsTitle')}</strong>
          </div>
          {slots.length === 0 ? (
            <div className="empty-state" style={{ padding: 36 }}>
              <div>{t('slots.emptyTitle')}</div>
              <div style={{ fontSize: 12 }}>
                {t('slots.emptyDescPrefix')}
                <code>tg:100001</code>
                {t('slots.emptyDescOr')}
                <code>acct:44</code>
                {t('slots.emptyDescSuffix')}
              </div>
            </div>
          ) : (
            <div style={{ overflowX: 'auto' }}>
              <table className="data-grid">
                <thead>
                  <tr>
                    <th>{t('slots.colProject')}</th>
                    <th>{t('slots.colIdentity')}</th>
                    <th>{t('slots.colPrimaryProxy')}</th>
                    <th>{t('slots.colOverrides')}</th>
                    <th>{t('slots.colDomainsTags')}</th>
                    <th>{t('slots.colConnect')}</th>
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
                              {s.primary_exit_ip ?? t('common.unchecked')}
                            </div>
                          </>
                        ) : (
                          <span className="pill pill-red">{t('slots.noProxy')}</span>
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
                          {s.required_tags.map((tag) => (
                            <span key={tag} className="pill pill-blue">
                              #{tag}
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
                              onToast(t('slots.copyHttpToast'));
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
                              onToast(t('slots.copySocksToast'));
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
                            title={t('slots.hotSwapTitle')}
                            disabled={proxies.length < 2}
                            onClick={async () => {
                              try {
                                const res = await api.swapSlot(s.id);
                                onToast(
                                  t('slots.slotSwappedToast', {
                                    target:
                                      res.slot.primary_proxy_label ??
                                      res.slot.primary_proxy_id ??
                                      '—',
                                  })
                                );
                                onRefresh();
                              } catch (e) {
                                onToast(t('common.error', { message: localizeApiError(e, t) }));
                              }
                            }}
                          >
                            <ArrowLeftRight size={13} />
                          </button>
                          <button
                            type="button"
                            className="btn-icon"
                            title={t('slots.deleteSlotTitle')}
                            onClick={async () => {
                              await api.deleteSlot(s.id);
                              onToast(t('slots.slotDeletedToast'));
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
        title={t('slots.createProjectTitle')}
        onClose={() => setProjModal(false)}
        footer={
          <>
            <button type="button" className="btn" onClick={() => setProjModal(false)}>
              {t('common.cancel')}
            </button>
            <button type="button" className="btn btn-primary" onClick={createProject}>
              {t('common.create')}
            </button>
          </>
        }
      >
        <div className="form-grid">
          <div className="field">
            <label>{t('slots.slugLabel')}</label>
            <input className="input" value={slug} onChange={(e) => setSlug(e.target.value)} />
          </div>
          <div className="field">
            <label>{t('slots.nameLabel')}</label>
            <input className="input" value={name} onChange={(e) => setName(e.target.value)} />
          </div>
          <div className="field">
            <label>{t('slots.limitLabel')}</label>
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
          <label>{t('slots.declaredDomainsLabel')}</label>
          <input className="input" value={declared} onChange={(e) => setDeclared(e.target.value)} />
        </div>
        <div className="field">
          <label>{t('slots.exclusiveDomainsLabel')}</label>
          <input className="input" value={exclusive} onChange={(e) => setExclusive(e.target.value)} />
        </div>
      </ModalDialog>

      <ModalDialog
        open={slotModal}
        title={t('slots.createSlotTitle')}
        onClose={() => setSlotModal(false)}
        footer={
          <>
            <button type="button" className="btn" onClick={() => setSlotModal(false)}>
              {t('common.cancel')}
            </button>
            <button type="button" className="btn btn-primary" onClick={createSlot}>
              {t('slots.allocateSlotBtn')}
            </button>
          </>
        }
      >
        <div className="form-grid">
          <div className="field">
            <label>{t('slots.projectLabel')}</label>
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
            <label>{t('slots.extIdLabel')}</label>
            <input
              className="input"
              placeholder="tg:100001 / acct:44"
              value={extId}
              onChange={(e) => setExtId(e.target.value)}
            />
          </div>
          <div className="field">
            <label>{t('slots.slotLabelField')}</label>
            <input
              className="input"
              placeholder={t('slots.slotLabelPlaceholder')}
              value={slotLabel}
              onChange={(e) => setSlotLabel(e.target.value)}
            />
          </div>
          <div className="field">
            <label>{t('slots.limitOverrideLabel')}</label>
            <input
              className="input"
              type="number"
              min={1}
              placeholder={t('slots.limitOverridePlaceholder')}
              value={limitOverride}
              onChange={(e) => setLimitOverride(e.target.value)}
            />
          </div>
          <div className="field">
            <label>{t('slots.isolationLabel')}</label>
            <select
              className="select"
              value={isolation}
              onChange={(e) => setIsolation(e.target.value as IsolationMode)}
            >
              <option value="shared_by_domain">{t('slots.isolationShared')}</option>
              <option value="exclusive_proxy">{t('slots.isolationExclusive')}</option>
              <option value="shared_readonly">{t('slots.isolationSharedReadonly')}</option>
            </select>
          </div>
          <div className="field">
            <label>{t('slots.failoverLabel')}</label>
            <select
              className="select"
              value={failover}
              onChange={(e) => setFailover(e.target.value as FailoverMode)}
            >
              <option value="per_domain">{t('slots.failoverPerDomain')}</option>
              <option value="whole_slot">{t('slots.failoverWholeSlot')}</option>
            </select>
          </div>
        </div>
        <div className="field">
          <label>{t('slots.requiredTagsLabel')}</label>
          <input
            className="input"
            placeholder="fast-eu"
            value={slotTags}
            onChange={(e) => setSlotTags(e.target.value)}
          />
        </div>
        <div className="field">
          <label>{t('slots.targetDomainsLabel')}</label>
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
