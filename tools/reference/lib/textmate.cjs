const fs = require('node:fs');
const path = require('node:path');
const textmate = require('vscode-textmate');
const { sha256, json } = require('./files.cjs');

async function createRegistry({ grammar = [], extension = [] }) {
  const files = new Map();
  const injections = new Map();
  for (const source of extension) {
    const { manifest, directory, read } = typeof source === 'string'
      ? { manifest: json(path.join(source, 'package.json')), directory: path.resolve(source) }
      : source;
    for (const entry of manifest.contributes?.grammars ?? []) {
      files.set(entry.scopeName, { path: path.join(directory, entry.path), read: () => read?.(entry.path) });
      for (const target of entry.injectTo ?? []) {
        const scopes = injections.get(target) ?? [];
        scopes.push(entry.scopeName);
        injections.set(target, scopes);
      }
    }
  }
  for (const file of grammar) {
    const bytes = fs.readFileSync(file);
    const raw = textmate.parseRawGrammar(bytes.toString('utf8'), file);
    files.set(raw.scopeName, { path: path.resolve(file), bytes, raw });
  }

  const oniguruma = require('vscode-oniguruma');
  const wasmPath = path.join(path.dirname(require.resolve('vscode-oniguruma')), 'onig.wasm');
  const wasm = fs.readFileSync(wasmPath);
  await oniguruma.loadWASM(wasm);
  const loaded = {};
  const missing = new Set();
  const registry = new textmate.Registry({
    onigLib: Promise.resolve({
      createOnigScanner: patterns => new oniguruma.OnigScanner(patterns),
      createOnigString: value => new oniguruma.OnigString(value),
    }),
    loadGrammar: async scope => {
      const entry = files.get(scope);
      if (!entry) { missing.add(scope); return null; }
      const file = entry.path;
      const bytes = entry.bytes ?? entry.read?.() ?? fs.readFileSync(file);
      const raw = entry.raw ?? textmate.parseRawGrammar(bytes.toString('utf8'), file);
      if (raw.scopeName !== scope) throw new Error(`grammar scope differs in ${file}`);
      loaded[scope] = {
        path: file,
        sha256: sha256(bytes),
        version: raw.version ?? null,
        injections: injections.get(scope) ?? [],
      };
      return raw;
    },
    getInjections: scope => injections.get(scope) ?? [],
  });
  function identity(name) {
    return { version: require(`${name}/package.json`).version, sha256: sha256(fs.readFileSync(require.resolve(name))) };
  }
  return {
    registry,
    provenance: () => ({
      node: process.version,
      textmate: identity('vscode-textmate'),
      oniguruma: { ...identity('vscode-oniguruma'), wasmSha256: sha256(wasm) },
      grammars: loaded,
      missingScopes: [...missing].sort(),
    }),
  };
}

// Keep the upstream theme matcher in one place; color references do not load WASM.
function foregroundMatcher(settings) {
  const registry = new textmate.Registry({ theme: { settings }, loadGrammar: async () => null });
  const matcher = registry._syncRegistry;
  const defaultColor = matcher.getDefaults().foregroundId;
  if (!Number.isInteger(defaultColor)) throw new Error('unsupported TextMate theme metadata');
  const colors = registry.getColorMap();
  const cache = new Map();
  return {
    foreground(scopes) {
      const key = scopes.join('\t');
      if (cache.has(key)) return cache.get(key);
      let color = defaultColor, parent = null;
      for (const scopeName of scopes) {
        parent = { parent, scopeName };
        const result = matcher.themeMatch(parent);
        if (result?.foregroundId) color = result.foregroundId;
      }
      const foreground = colors[color].toLowerCase();
      cache.set(key, foreground);
      return foreground;
    },
    dispose: () => registry.dispose(),
  };
}

module.exports = { createRegistry, foregroundMatcher, INITIAL: textmate.INITIAL };
