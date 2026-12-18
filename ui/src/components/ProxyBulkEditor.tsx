import { useMemo, useRef, useState } from 'react';
import { Sparkles } from 'lucide-react';
import { useI18n } from '../i18n/context';
import type { ProxyProtocol } from '../types';
import { parseBulkLinesLive, type BulkParseSummary, type LineNote } from '../utils/proxyParser';

const LINE_HEIGHT = 22;
const VIEWPORT_BUFFER = 12;

interface Props {
  value: string;
  onChange: (next: string) => void;
  defaultProtocol: ProxyProtocol;
  parsed: BulkParseSummary;
}

const SAMPLE_PLACEHOLDER = [
  'socks5://user:pass@185.10.20.30:1080 #fast-eu {DE Sniper 1}',
  '185.10.20.31:8000:login:secret #fast-eu',
  '91.20.30.40:9000@u:p [https://mobile.example/rotate?k=1] #mobile-de',
].join('\n');

export function ProxyBulkEditor({ value, onChange, defaultProtocol, parsed }: Props) {
  const { t, tp } = useI18n();
  const textareaRef = useRef<HTMLTextAreaElement>(null);
  const gutterRef = useRef<HTMLDivElement>(null);
  const highlightRef = useRef<HTMLDivElement>(null);

  const [scrollTop, setScrollTop] = useState(0);
  const [viewportHeight, setViewportHeight] = useState(240);

  const placeholderParsed = useMemo(
    () => parseBulkLinesLive(SAMPLE_PLACEHOLDER, defaultProtocol, []),
    [defaultProtocol]
  );

  const handleScroll = () => {
    const ta = textareaRef.current;
    if (!ta) return;
    if (highlightRef.current) {
      highlightRef.current.scrollTop = ta.scrollTop;
      highlightRef.current.scrollLeft = ta.scrollLeft;
    }
    if (gutterRef.current) {
      gutterRef.current.scrollTop = ta.scrollTop;
    }
    setScrollTop(ta.scrollTop);
    if (ta.clientHeight !== viewportHeight && ta.clientHeight > 0) {
      setViewportHeight(ta.clientHeight);
    }
  };

  const handleClean = () => {
    const cleanText = parsed.lines
      .filter((l) => l.status === 'valid' || l.status === 'comment')
      .map((l) => l.raw)
      .join('\n');
    onChange(cleanText);
    textareaRef.current?.focus();
  };

  const isEmpty = value.length === 0;
  const totalLines = isEmpty ? placeholderParsed.lines.length : parsed.lines.length;
  const totalContentHeight = Math.max(totalLines * LINE_HEIGHT + 20, viewportHeight);

  // Virtualized visible window: renders only ~25-40 DOM nodes even on 10,000 lines!
  const startIndex = Math.max(0, Math.floor(scrollTop / LINE_HEIGHT) - VIEWPORT_BUFFER);
  const visibleCount = Math.ceil(viewportHeight / LINE_HEIGHT) + VIEWPORT_BUFFER * 2;
  const endIndex = Math.min(totalLines, startIndex + visibleCount);
  const offsetY = startIndex * LINE_HEIGHT;

  const activeLines = isEmpty ? placeholderParsed.lines : parsed.lines;
  const visibleSlice = activeLines.slice(startIndex, endIndex);

  const formatNote = (note: LineNote): string => {
    switch (note.code) {
      case 'duplicate_batch':
        return t('bulkEditor.noteDuplicateBatch', { line: note.line });
      case 'duplicate_db':
        return t('bulkEditor.noteDuplicateDb');
      case 'invalid_protocol':
        return t('bulkEditor.noteInvalidProtocol', { scheme: note.scheme });
      case 'invalid_host_port':
        return t('bulkEditor.noteInvalidHostPort');
      case 'missing_port':
        return t('bulkEditor.noteMissingPort');
      case 'invalid_port_format':
        return t('bulkEditor.noteInvalidPortFormat');
    }
  };

  return (
    <div className="pe-root">
      <div className="pe-frame">
        {/* Left Line Number + Status Dot Gutter */}
        <div ref={gutterRef} className="pe-gutter" aria-hidden="true">
          <div style={{ height: totalContentHeight, position: 'relative' }}>
            <div style={{ transform: `translateY(${offsetY}px)`, paddingTop: 10 }}>
              {visibleSlice.map((line) => (
                <div
                  key={line.lineNumber}
                  className={`pe-gutter-row ${isEmpty ? 'pe-placeholder-row' : ''} pe-row-${line.status}`}
                >
                  <span className="pe-ln mono">{line.lineNumber}</span>
                  <span className={`pe-dot pe-dot-${isEmpty ? 'empty' : line.status}`} />
                </div>
              ))}
            </div>
          </div>
        </div>

        {/* Synchronized Highlight Overlay + Transparent Native Textarea */}
        <div className="pe-editor-pane">
          <div ref={highlightRef} className="pe-highlight" aria-hidden="true">
            <div style={{ height: totalContentHeight, minWidth: '100%', position: 'relative' }}>
              <div style={{ transform: `translateY(${offsetY}px)`, padding: '10px 14px' }}>
                {visibleSlice.map((line) => (
                  <div
                    key={line.lineNumber}
                    className={`pe-code-line ${
                      isEmpty ? 'pe-placeholder-row' : `pe-bg-${line.status}`
                    }`}
                  >
                    <span className="pe-code-tokens">
                      {line.tokens.length === 0
                        ? '\u00A0'
                        : line.tokens.map((tok, ti) => (
                            <span key={ti} className={`pe-tok-${tok.kind}`}>
                              {tok.text}
                            </span>
                          ))}
                    </span>
                    {!isEmpty && line.note && (
                      <span className={`pe-inline-note pe-note-${line.status}`}>
                        {formatNote(line.note)}
                      </span>
                    )}
                  </div>
                ))}
              </div>
            </div>
          </div>

          <textarea
            ref={textareaRef}
            className="pe-textarea mono"
            aria-label={t('bulkEditor.ariaLabel')}
            autoFocus
            spellCheck={false}
            autoCorrect="off"
            autoCapitalize="off"
            wrap="off"
            value={value}
            onChange={(e) => onChange(e.target.value)}
            onScroll={handleScroll}
          />
        </div>
      </div>

      {/* Live Status Strip + Color Legend + 1-Click Clean */}
      <div className="pe-statusbar">
        <div className="pe-counts mono">
          <span className="pe-stat">
            <span className="dot dot-green" />
            <span>{t('bulkEditor.validCount', { count: parsed.validCount })}</span>
          </span>
          {parsed.duplicateCount > 0 && (
            <span className="pe-stat" style={{ color: 'var(--amber)' }}>
              <span className="dot dot-amber" />
              <span>{tp('bulkEditor.duplicateCount', parsed.duplicateCount)}</span>
            </span>
          )}
          {parsed.errorCount > 0 && (
            <span className="pe-stat" style={{ color: 'var(--red)' }}>
              <span className="dot dot-red" />
              <span>{tp('bulkEditor.errorCount', parsed.errorCount)}</span>
            </span>
          )}
        </div>

        <div className="pe-status-right">
          {parsed.duplicateCount + parsed.errorCount > 0 ? (
            <button type="button" className="btn btn-xs" onClick={handleClean}>
              <Sparkles size={11} /> {t('bulkEditor.cleanBtn')}
            </button>
          ) : (
            <div className="pe-legend mono" aria-hidden="true">
              <span className="pe-tok-scheme">proto</span>
              <span className="pe-tok-host">host</span>
              <span className="pe-tok-port">port</span>
              <span className="pe-tok-user">user</span>
              <span className="pe-tok-pass">pass</span>
              <span className="pe-tok-tag">#tag</span>
              <span className="pe-tok-label">{'{label}'}</span>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
