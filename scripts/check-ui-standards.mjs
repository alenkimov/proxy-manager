import fs from 'node:fs';
import path from 'node:path';

const REPO_ROOT = path.resolve(import.meta.dirname, '..');
const UI_SRC = path.join(REPO_ROOT, 'ui', 'src');

function walk(dir) {
  const out = [];
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      out.push(...walk(full));
    } else if (/\.(css|ts|tsx)$/.test(entry.name)) {
      out.push(full);
    }
  }
  return out;
}

const violations = [];
const files = walk(UI_SRC);

const BANNED_RULES = [
  {
    id: 'DS-22-MOTION-ALL',
    regex: /transition\s*:\s*all\b|transition-all\b/i,
    msg: 'Banned transition: all / transition-all (DS-22)',
  },
  {
    id: 'DS-22-EASE-IN',
    regex: /\bease-in\b/i,
    msg: 'Banned ease-in timing curve (DS-22)',
  },
  {
    id: 'DS-22-BLUR',
    regex: /backdrop-filter\s*:\s*blur|backdrop-blur/i,
    msg: 'Banned gratuitous backdrop-blur (DS-22)',
  },
  {
    id: 'DS-22-PULSE-DOT',
    regex: /animate-ping|animate-pulse/i,
    msg: 'Banned pulsing/pinging status indicator (DS-22)',
  },
  {
    id: 'DS-22-PURPLE-SLOP',
    regex: /\b(purple|violet|fuchsia|indigo)-\d{2,3}\b|#6d28d9|#c4b5fd/i,
    msg: 'Banned purple/violet/fuchsia/indigo AI-slop color (DS-22)',
  },
  {
    id: 'DS-16-MONOGRAM',
    regex: /\bMONOGRAM\b|<svg[\s\S]{0,200}<text\b/i,
    msg: 'Banned brand monogram/SVG-text stub (DS-16)',
  },
  {
    id: 'VG-02-AS-ANY',
    regex: /\bas\s+any\b/,
    msg: 'Banned TypeScript `as any` cast (VG-02)',
  },
  {
    id: 'DS-10-SMALL-FONT',
    regex: /font-size:\s*(?:[0-9]|10)(?:\.\d+)?px|fontSize:\s*(?:[0-9]|10)(?:\.\d+)?\b/,
    msg: 'Font size below 11px floor (DS-10)',
  },
  {
    id: 'NT-05-DESKTOP-BOTTOM-TOAST',
    regex: /\.toast\s*\{[^}]*bottom\s*:[^}]*right\s*:|\.toast\s*\{[^}]*right\s*:[^}]*bottom\s*:/s,
    msg: 'Banned desktop bottom-right floating toast (NT-05)',
  },
];

for (const file of files) {
  const rel = path.relative(REPO_ROOT, file).replace(/\\/g, '/');
  const content = fs.readFileSync(file, 'utf8');
  const lines = content.split(/\r?\n/);

  for (const rule of BANNED_RULES) {
    if (rule.regex.flags.includes('s')) {
      if (rule.regex.test(content)) {
        violations.push(`[${rule.id}] ${rel}: ${rule.msg}`);
      }
      continue;
    }
    lines.forEach((line, idx) => {
      if (rule.regex.test(line)) {
        violations.push(`[${rule.id}] ${rel}:${idx + 1}: ${rule.msg}`);
      }
    });
  }
}

const stylesPath = path.join(UI_SRC, 'styles.css');
const styles = fs.readFileSync(stylesPath, 'utf8');
if (!styles.includes('prefers-reduced-motion')) {
  violations.push('[DS-22-REDUCED-MOTION] ui/src/styles.css: missing @media (prefers-reduced-motion: reduce)');
}

const appTsx = fs.readFileSync(path.join(UI_SRC, 'App.tsx'), 'utf8');
if (/sidebar-brand-ver/.test(appTsx)) {
  violations.push('[VER-06-HEADER-STAMP] ui/src/App.tsx: version stamp must live quietly in footer, not sidebar header');
}

const updateDialogPath = path.join(UI_SRC, 'components', 'UpdateDialog.tsx');
if (!fs.existsSync(updateDialogPath)) {
  violations.push('[UPD-04-DIALOG] ui/src/components/UpdateDialog.tsx: missing unified UpdateDialog');
} else {
  const ud = fs.readFileSync(updateDialogPath, 'utf8');
  for (const key of ['update.btnUpdate', 'update.btnRemindLater', 'update.btnSkipVersion']) {
    if (!ud.includes(key)) {
      violations.push(`[UPD-04-BUTTONS] ui/src/components/UpdateDialog.tsx: missing required button key '${key}'`);
    }
  }
}

const viteCfg = fs.readFileSync(path.join(REPO_ROOT, 'ui', 'vite.config.ts'), 'utf8');
if (!/port:\s*5174\b/.test(viteCfg)) {
  violations.push('[PORT-04-VITE] ui/vite.config.ts: dev port must be 5174 per PORTS_AND_SERVICES_REGISTRY');
}

if (violations.length > 0) {
  console.error('UI standards check FAILED:');
  for (const v of violations) {
    console.error(`  - ${v}`);
  }
  process.exit(1);
}

console.log(`UI standards check passed (${files.length} files scanned, 0 violations).`);
