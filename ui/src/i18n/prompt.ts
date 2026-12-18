import { enPrompt } from './en.ts';
import type { Locale } from './plural.ts';
import { ruPrompt } from './ru.ts';

export interface IntegrationPromptOptions {
  locale: Locale;
  includeTelemetry: boolean;
  includeMigration: boolean;
  localProxyBind: string;
  localUiUrl: string;
  proxyPort: string;
  apiPort: string;
}

export function buildIntegrationPrompt(opts: IntegrationPromptOptions): string {
  const tpl = opts.locale === 'ru' ? ruPrompt : enPrompt;
  const header = tpl.header
    .replaceAll('__PROXY_PORT__', opts.proxyPort)
    .replaceAll('__API_PORT__', opts.apiPort)
    .replaceAll('__LOCAL_UI_URL__', opts.localUiUrl)
    .replaceAll('__LOCAL_PROXY_BIND__', opts.localProxyBind);

  const telemetryBlock = opts.includeTelemetry ? `\n${tpl.telemetry}` : '';
  const modeBlock = opts.includeMigration ? `\n${tpl.migration}` : `\n${tpl.dualMode}`;
  const planBlock = tpl.plan
    .replaceAll('__TELEMETRY_CLAUSE__', opts.includeTelemetry ? tpl.planTelemetryClause : '')
    .replaceAll('__LOCAL_UI_URL__', opts.localUiUrl);

  return `${header}${telemetryBlock}${modeBlock}\n${planBlock}`;
}
