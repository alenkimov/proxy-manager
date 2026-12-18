import { useMemo, useState } from 'react';
import { Check, Copy, Terminal } from 'lucide-react';
import { useI18n } from '../i18n/context';
import { buildIntegrationPrompt } from '../i18n/prompt';
import type { SummaryResponse } from '../types';

interface Props {
  summary: SummaryResponse | null;
  onToast: (msg: string) => void;
}

export function IntegrationView({ summary, onToast }: Props) {
  const { locale, t } = useI18n();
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

  const promptText = useMemo(
    () =>
      buildIntegrationPrompt({
        locale,
        includeTelemetry,
        includeMigration,
        localProxyBind,
        localUiUrl,
        proxyPort,
        apiPort,
      }),
    [locale, includeTelemetry, includeMigration, apiPort, localProxyBind, localUiUrl, proxyPort]
  );

  const handleCopy = async () => {
    await navigator.clipboard.writeText(promptText);
    setCopied(true);
    onToast(t('integration.copiedToast'));
    setTimeout(() => setCopied(false), 2000);
  };

  return (
    <>
      <header className="command-bar">
        <div className="command-left">
          <span className="page-title">{t('integration.title')}</span>
          <span className="muted" style={{ fontSize: 12 }}>
            {t('integration.subtitle')}
          </span>
        </div>
      </header>

      <div className="scroll-pane">
        <section className="surface-card">
          <div className="surface-card-head">
            <div className="row-flex" style={{ gap: 8 }}>
              <Terminal size={13} className="sec" />
              <strong style={{ fontSize: 12.5 }}>{t('integration.promptCardTitle')}</strong>
              <span className="mono muted" style={{ fontSize: 11 }}>
                {t('integration.charsCount', { count: promptText.length })}
              </span>
            </div>
            <button type="button" className="btn btn-xs btn-primary" onClick={handleCopy}>
              {copied ? <Check size={11} /> : <Copy size={11} />}{' '}
              {copied ? t('integration.copiedBtn') : t('integration.copyPromptBtn')}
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
                <span>{t('integration.optTelemetry')}</span>
              </label>
              <label style={{ display: 'flex', alignItems: 'center', gap: 7, fontSize: 12, cursor: 'pointer' }}>
                <input
                  type="checkbox"
                  checked={includeMigration}
                  onChange={(e) => setIncludeMigration(e.target.checked)}
                />
                <span>{t('integration.optMigration')}</span>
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
