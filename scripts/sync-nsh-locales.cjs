// Regenerate NSH's bundled rust-i18n catalog from the existing Toolkit copy.
// Use --check to ensure the committed catalog matches its sources.
const fs = require('node:fs');
const path = require('node:path');

const root = path.join(__dirname, '..');
const read = name => fs.readFileSync(path.join(root, name), 'utf8');
const appLocales = 'apps/toolkit/assets/i18n';
const rtonLocales = 'crates/tools/rton-tool/assets/rton/i18n';
const pamSource = 'crates/tools/pam-tool/src/i18n.rs';
const destination = path.join(root, 'apps/toolkit-nsh/locales/toolkit.json');

function insert(messages, key, value, where) {
  if (Object.hasOwn(messages, key)) throw new Error(`${where}: duplicate message ${key}`);
  messages[key] = value;
}

function fluent(filename, prefix, messages) {
  for (const [index, line] of read(filename).split(/\r?\n/).entries()) {
    if (!line.trim() || line.trimStart().startsWith('#')) continue;
    const where = `${filename}:${index + 1}`;
    const match = /^([\w-]+)\s*=\s*(.*)$/.exec(line);
    if (!match) throw new Error(`${where}: expected a one-line Fluent message`);
    const [, key, value] = match;
    const placeable = /\{\s*\$([\w-]+)\s*\}/g;
    // Do not silently change selectors, terms, attributes, or interpolation.
    if (/[{}]|%\{/.test(value.replace(placeable, ''))) {
      throw new Error(`${where}: unsupported Fluent expression in ${key}`);
    }
    insert(messages, prefix + key, value.trimEnd().replace(placeable, '%{$1}'), where);
  }
}

function pam() {
  const source = read(pamSource);
  const en = {}, zh = {};
  const literal = '"(?:[^"\\\\]|\\\\.)*"';
  const arm = new RegExp(
    String.raw`\((Locale::ZhCn|_),\s*(${literal})\)\s*=>\s*(\{\s*)?(${literal})\s*(?:\}\s*)?,?`,
    'g',
  );
  const count = (source.match(/^\s*\((?:Locale::ZhCn|_),/gm) || []).length;
  const matches = Array.from(source.matchAll(arm));
  if (!count || count !== matches.length) throw new Error(`Unsupported PAM translation arm: ${pamSource}`);
  for (const [, locale, key, , value] of matches) {
    insert(locale === '_' ? en : zh, 'pam.' + JSON.parse(key), JSON.parse(value), pamSource);
  }
  return { en, zh };
}

const languages = { en: 'en-US', es: 'es-ES', fr: 'fr-FR', ru: 'ru-RU', zh: 'zh-CN' };
const pamMessages = pam();
const catalog = { _version: 2 };
for (const [language, code] of Object.entries(languages)) {
  const messages = {};
  fluent(`${appLocales}/${code}.ftl`, '', messages);
  fluent(`${rtonLocales}/${code}.ftl`, 'rton.', messages);
  Object.assign(messages, pamMessages[language]);
  for (const [key, value] of Object.entries(messages)) {
    (catalog[key] ??= {})[language] = value;
  }
}

const result = JSON.stringify(
  { _version: 2, ...Object.fromEntries(Object.entries(catalog).filter(([key]) => key !== '_version')
    .sort(([a], [b]) => a < b ? -1 : a > b ? 1 : 0)) },
  null,
  2,
) + '\n';
if (process.argv.includes('--check')) {
  if (!fs.existsSync(destination) || fs.readFileSync(destination, 'utf8') !== result) {
    console.error('NSH locale catalog is out of date. Run node scripts/sync-nsh-locales.cjs.');
    process.exitCode = 1;
  }
} else {
  fs.mkdirSync(path.dirname(destination), { recursive: true });
  fs.writeFileSync(destination, result);
}
