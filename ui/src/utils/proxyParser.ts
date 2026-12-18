import type { ProxyProtocol, ProxyView } from '../types';

export type TokenKind =
  | 'scheme'
  | 'punct'
  | 'host'
  | 'port'
  | 'user'
  | 'pass'
  | 'rot'
  | 'tag'
  | 'label'
  | 'comment'
  | 'plain'
  | 'error';

export interface HighlightToken {
  kind: TokenKind;
  text: string;
}

export type LineStatus =
  | 'empty'
  | 'comment'
  | 'valid'
  | 'duplicate_batch'
  | 'duplicate_db'
  | 'error';

export type LineNote =
  | { code: 'duplicate_batch'; line: number }
  | { code: 'duplicate_db' }
  | { code: 'invalid_protocol'; scheme: string }
  | { code: 'invalid_host_port' }
  | { code: 'missing_port' }
  | { code: 'invalid_port_format' };

export interface ParsedLine {
  lineNumber: number; // 1-based
  raw: string;
  status: LineStatus;
  tokens: HighlightToken[];
  note?: LineNote;
  duplicateOfLine?: number;
}

export interface BulkParseSummary {
  lines: ParsedLine[];
  validCount: number;
  duplicateCount: number;
  errorCount: number;
}

/**
 * Ultra-fast deterministic client-side proxy tokenizer + validator mirroring `pm-core/src/parser.rs`.
 * Invariant: `tokens.map(t => t.text).join('') === raw` for EVERY line, guaranteeing pixel-perfect
 * alignment between the transparent <textarea> caret and the highlighted overlay.
 */
export function parseBulkLinesLive(
  rawText: string,
  defaultProtocol: ProxyProtocol,
  existingProxies: ProxyView[]
): BulkParseSummary {
  const rawLines = rawText.split('\n');

  // Existing unauthenticated proxy endpoints (exact match guaranteed).
  const existingUnauth = new Set<string>();
  for (const p of existingProxies) {
    if (!p.has_auth) {
      existingUnauth.add(`${p.protocol}|${p.host.toLowerCase()}|${p.port}`);
    }
  }

  const seenFingerprints = new Map<string, number>();
  const lines: ParsedLine[] = new Array(rawLines.length);
  let validCount = 0;
  let duplicateCount = 0;
  let errorCount = 0;

  for (let i = 0; i < rawLines.length; i++) {
    const raw = rawLines[i];
    const lineNumber = i + 1;
    const trimmed = raw.trim();

    if (trimmed.length === 0) {
      lines[i] = {
        lineNumber,
        raw,
        status: 'empty',
        tokens: raw.length > 0 ? [{ kind: 'plain', text: raw }] : [],
      };
      continue;
    }

    if (trimmed.startsWith('#') || trimmed.startsWith('//')) {
      lines[i] = {
        lineNumber,
        raw,
        status: 'comment',
        tokens: [{ kind: 'comment', text: raw }],
      };
      continue;
    }

    const res = tokenizeAndParseLine(raw, defaultProtocol);
    if (!res.ok) {
      errorCount++;
      lines[i] = {
        lineNumber,
        raw,
        status: 'error',
        tokens: res.tokens,
        note: res.error,
      };
      continue;
    }

    const fp = `${res.protocol}|${res.host.toLowerCase()}|${res.port}|${res.user ?? ''}|${res.pass ?? ''}`;
    const prevLine = seenFingerprints.get(fp);
    if (prevLine !== undefined) {
      duplicateCount++;
      lines[i] = {
        lineNumber,
        raw,
        status: 'duplicate_batch',
        tokens: res.tokens,
        duplicateOfLine: prevLine,
        note: { code: 'duplicate_batch', line: prevLine },
      };
      continue;
    }
    seenFingerprints.set(fp, lineNumber);

    if (!res.user && existingUnauth.has(`${res.protocol}|${res.host.toLowerCase()}|${res.port}`)) {
      duplicateCount++;
      lines[i] = {
        lineNumber,
        raw,
        status: 'duplicate_db',
        tokens: res.tokens,
        note: { code: 'duplicate_db' },
      };
      continue;
    }

    validCount++;
    lines[i] = {
      lineNumber,
      raw,
      status: 'valid',
      tokens: res.tokens,
    };
  }

  return { lines, validCount, duplicateCount, errorCount };
}

type LineParseOut =
  | {
      ok: true;
      protocol: ProxyProtocol;
      host: string;
      port: number;
      user?: string;
      pass?: string;
      tokens: HighlightToken[];
    }
  | {
      ok: false;
      error: LineNote;
      tokens: HighlightToken[];
    };

function tokenizeAndParseLine(raw: string, defaultProtocol: ProxyProtocol): LineParseOut {
  // Paint per-character token classes, then collapse contiguous runs into HighlightTokens.
  // This makes exact span preservation effortless and O(line.length).
  const len = raw.length;
  const kinds: TokenKind[] = new Array(len).fill('plain');

  const paint = (start: number, end: number, kind: TokenKind) => {
    const s = Math.max(0, start);
    const e = Math.min(len, end);
    for (let k = s; k < e; k++) kinds[k] = kind;
  };

  // Skip leading whitespace to find the first main proxy token.
  let pos = 0;
  while (pos < len && isWs(raw.charCodeAt(pos))) pos++;
  const mainStart = pos;

  // Main token extends until first whitespace, `{`, `[` (if http), or `|http`.
  let mainEnd = mainStart;
  while (mainEnd < len) {
    const ch = raw[mainEnd];
    if (isWs(raw.charCodeAt(mainEnd))) break;
    if (ch === '{') break;
    if (
      ch === '[' &&
      (raw.startsWith('[http://', mainEnd) || raw.startsWith('[https://', mainEnd))
    ) {
      break;
    }
    if (
      ch === '|' &&
      (raw.startsWith('|http://', mainEnd) || raw.startsWith('|https://', mainEnd))
    ) {
      break;
    }
    mainEnd++;
  }

  // Highlight trailing suffixes: {Label}, [rotation_url], |rotation_url, #tag, raw http url
  let scan = mainEnd;
  while (scan < len) {
    if (isWs(raw.charCodeAt(scan))) {
      scan++;
      continue;
    }
    if (raw[scan] === '{') {
      const close = raw.indexOf('}', scan + 1);
      if (close !== -1) {
        paint(scan, close + 1, 'label');
        scan = close + 1;
        continue;
      }
    }
    if (raw[scan] === '[') {
      const close = raw.indexOf(']', scan + 1);
      if (close !== -1) {
        const inner = raw.slice(scan + 1, close).trim();
        if (inner.startsWith('http://') || inner.startsWith('https://')) {
          paint(scan, close + 1, 'rot');
          scan = close + 1;
          continue;
        }
      }
    }
    if (raw[scan] === '|') {
      let end = scan + 1;
      while (end < len && !isWs(raw.charCodeAt(end))) end++;
      const inner = raw.slice(scan + 1, end);
      if (inner.startsWith('http://') || inner.startsWith('https://')) {
        paint(scan, scan + 1, 'punct');
        paint(scan + 1, end, 'rot');
        scan = end;
        continue;
      }
    }
    if (raw[scan] === '#') {
      let end = scan + 1;
      while (end < len && !isWs(raw.charCodeAt(end))) end++;
      paint(scan, end, 'tag');
      scan = end;
      continue;
    }
    // Standalone token (either rotation url or label word)
    let end = scan;
    while (end < len && !isWs(raw.charCodeAt(end)) && raw[end] !== '{' && raw[end] !== '[') end++;
    const word = raw.slice(scan, end);
    if (word.startsWith('http://') || word.startsWith('https://')) {
      paint(scan, end, 'rot');
    } else {
      paint(scan, end, 'label');
    }
    scan = end;
  }

  // Parse the main token `[scheme://]endpoint`
  const main = raw.slice(mainStart, mainEnd);
  let protocol: ProxyProtocol = defaultProtocol;
  let bodyStart = mainStart;
  const schemeSep = main.indexOf('://');
  if (schemeSep !== -1) {
    const schemeRaw = main.slice(0, schemeSep).toLowerCase();
    if (schemeRaw === 'http') protocol = 'http';
    else if (schemeRaw === 'https') protocol = 'https';
    else if (schemeRaw === 'socks5' || schemeRaw === 'socks5h' || schemeRaw === 'socks') {
      protocol = 'socks5';
    } else {
      paint(mainStart, mainStart + schemeSep + 3, 'error');
      return {
        ok: false,
        error: { code: 'invalid_protocol', scheme: schemeRaw },
        tokens: collapseTokens(raw, kinds),
      };
    }
    paint(mainStart, mainStart + schemeSep, 'scheme');
    paint(mainStart + schemeSep, mainStart + schemeSep + 3, 'punct');
    bodyStart = mainStart + schemeSep + 3;
  }

  // Trim trailing slash from body (but keep it painted as punct)
  let bodyEnd = mainEnd;
  while (bodyEnd > bodyStart && raw[bodyEnd - 1] === '/') {
    paint(bodyEnd - 1, bodyEnd, 'punct');
    bodyEnd--;
  }

  const body = raw.slice(bodyStart, bodyEnd);
  const atIdx = body.lastIndexOf('@');

  if (atIdx !== -1) {
    const left = body.slice(0, atIdx);
    const right = body.slice(atIdx + 1);
    const leftHP = tryParseHostPort(left);
    const rightHP = tryParseHostPort(right);

    paint(bodyStart + atIdx, bodyStart + atIdx + 1, 'punct');

    if (rightHP) {
      // user:pass@host:port
      const creds = paintUserPass(raw, bodyStart, bodyStart + atIdx, paint);
      paintHostPort(bodyStart + atIdx + 1, rightHP, paint);
      return {
        ok: true,
        protocol,
        host: rightHP.host,
        port: rightHP.port,
        user: creds.user,
        pass: creds.pass,
        tokens: collapseTokens(raw, kinds),
      };
    }
    if (leftHP) {
      // host:port@user:pass
      paintHostPort(bodyStart, leftHP, paint);
      const creds = paintUserPass(raw, bodyStart + atIdx + 1, bodyEnd, paint);
      return {
        ok: true,
        protocol,
        host: leftHP.host,
        port: leftHP.port,
        user: creds.user,
        pass: creds.pass,
        tokens: collapseTokens(raw, kinds),
      };
    }

    paint(bodyStart, bodyEnd, 'error');
    return {
      ok: false,
      error: { code: 'invalid_host_port' },
      tokens: collapseTokens(raw, kinds),
    };
  }

  // Case 2a: plain host:port
  const directHP = tryParseHostPort(body);
  if (directHP) {
    paintHostPort(bodyStart, directHP, paint);
    return {
      ok: true,
      protocol,
      host: directHP.host,
      port: directHP.port,
      tokens: collapseTokens(raw, kinds),
    };
  }

  // Case 2b: host:port:user:pass (password may contain `:`)
  const c1 = body.indexOf(':');
  if (c1 > 0) {
    const c2 = body.indexOf(':', c1 + 1);
    if (c2 > c1 + 1) {
      const c3 = body.indexOf(':', c2 + 1);
      const host = body.slice(0, c1);
      const portStr = body.slice(c1 + 1, c2);
      const port = parsePort(portStr);
      if (port !== null && c3 > c2 + 1) {
        const user = body.slice(c2 + 1, c3);
        const pass = body.slice(c3 + 1);
        paint(bodyStart, bodyStart + c1, 'host');
        paint(bodyStart + c1, bodyStart + c1 + 1, 'punct');
        paint(bodyStart + c1 + 1, bodyStart + c2, 'port');
        paint(bodyStart + c2, bodyStart + c2 + 1, 'punct');
        paint(bodyStart + c2 + 1, bodyStart + c3, 'user');
        paint(bodyStart + c3, bodyStart + c3 + 1, 'punct');
        paint(bodyStart + c3 + 1, bodyEnd, 'pass');
        return {
          ok: true,
          protocol,
          host,
          port,
          user,
          pass,
          tokens: collapseTokens(raw, kinds),
        };
      }
    }
  }

  paint(bodyStart, bodyEnd, 'error');
  const reason: LineNote = !body.includes(':')
    ? { code: 'missing_port' }
    : { code: 'invalid_port_format' };
  return {
    ok: false,
    error: reason,
    tokens: collapseTokens(raw, kinds),
  };
}

interface HostPortSpan {
  host: string;
  port: number;
  hostStart: number;
  hostEnd: number;
  colonIdx: number;
  portStart: number;
  portEnd: number;
}

function tryParseHostPort(s: string): HostPortSpan | null {
  if (s.startsWith('[')) {
    const close = s.indexOf(']:');
    if (close <= 1) return null;
    const host = s.slice(1, close);
    const portStr = s.slice(close + 2);
    const port = parsePort(portStr);
    if (port === null) return null;
    return {
      host,
      port,
      hostStart: 0,
      hostEnd: close + 1,
      colonIdx: close + 1,
      portStart: close + 2,
      portEnd: s.length,
    };
  }
  const colon = s.lastIndexOf(':');
  if (colon <= 0) return null;
  const host = s.slice(0, colon);
  if (host.includes(':') || host.includes('@')) return null;
  const port = parsePort(s.slice(colon + 1));
  if (port === null) return null;
  return {
    host,
    port,
    hostStart: 0,
    hostEnd: colon,
    colonIdx: colon,
    portStart: colon + 1,
    portEnd: s.length,
  };
}

function parsePort(s: string): number | null {
  if (!/^\d{1,5}$/.test(s)) return null;
  const n = Number(s);
  return n >= 1 && n <= 65535 ? n : null;
}

function paintHostPort(
  offset: number,
  hp: HostPortSpan,
  paint: (s: number, e: number, k: TokenKind) => void
) {
  paint(offset + hp.hostStart, offset + hp.hostEnd, 'host');
  paint(offset + hp.colonIdx, offset + hp.colonIdx + 1, 'punct');
  paint(offset + hp.portStart, offset + hp.portEnd, 'port');
}

function paintUserPass(
  raw: string,
  start: number,
  end: number,
  paint: (s: number, e: number, k: TokenKind) => void
): { user?: string; pass?: string } {
  const seg = raw.slice(start, end);
  if (!seg) return {};
  const colon = seg.indexOf(':');
  if (colon === -1) {
    paint(start, end, 'user');
    return { user: seg };
  }
  paint(start, start + colon, 'user');
  paint(start + colon, start + colon + 1, 'punct');
  paint(start + colon + 1, end, 'pass');
  return { user: seg.slice(0, colon), pass: seg.slice(colon + 1) };
}

function collapseTokens(raw: string, kinds: TokenKind[]): HighlightToken[] {
  const tokens: HighlightToken[] = [];
  if (raw.length === 0) return tokens;
  let curKind = kinds[0];
  let curStart = 0;
  for (let i = 1; i < raw.length; i++) {
    if (kinds[i] !== curKind) {
      tokens.push({ kind: curKind, text: raw.slice(curStart, i) });
      curKind = kinds[i];
      curStart = i;
    }
  }
  tokens.push({ kind: curKind, text: raw.slice(curStart) });
  return tokens;
}

function isWs(code: number): boolean {
  return code === 32 || code === 9 || code === 13;
}
