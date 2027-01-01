// Select benchmarks by tracing each target's modules, included files,
// and workspace dependencies. Files included directly by a target count
// even when their directory would otherwise be ignored.

import { appendFileSync, existsSync, readFileSync } from 'node:fs'
import { basename, dirname, join, relative, resolve, sep } from 'node:path'
import { pathToFileURL } from 'node:url'

import { ROOT, changedPackages, readChanges, workspacePackages } from './cargo-changes.mjs'

const PACKAGE = 'lumink-benchmarks'
export const TARGETS = ['dart', 'go', 'graphql', 'lua', 'markdown', 'php', 'python', 'rust', 'scanners', 'toml', 'typescript', 'yaml']

// Read each revision's requirements, including the former single all-language feature.
export function buildFeatures(pkg, names) {
  const features = new Set()
  for (const name of names) {
    const bench = pkg.targets.find(t => t.name === name && t.kind.includes('bench'))
    if (!bench || !TARGETS.includes(name)) throw new Error('Unknown benchmark target ' + name)
    for (const feature of bench['required-features'] ?? []) features.add(feature)
  }
  return [...features].sort().join(',')
}

export function benchmarkInputs(manifest) {
  const [header, ...rows] = manifest.trimEnd().split(/\r?\n/)
  if (header !== 'language\tsize\tpath') throw new Error('Expected a revision with a checked-in benchmark corpus')
  return rows.map((row) => {
    const [language, size, path] = row.split('\t')
    const family = ['javascript', 'jsx', 'tsx', 'json', 'jsonc'].includes(language) ? 'typescript' : language
    const target = TARGETS.includes(family) ? family : 'scanners'
    return { language, size, path, target }
  })
}

// Changes to these files can change the result of every benchmark.
const ALL_FILES = [
  '.github/workflows/codspeed.yml',
  '.github/scripts/codspeed-baseline.mjs',
  '.github/scripts/codspeed-changes.mjs',
  '.github/scripts/cargo-changes.mjs',
  'rust-toolchain',
  'rust-toolchain.toml',
]
const ALL_PREFIXES = ['.cargo/']

// Changed files that cannot change a benchmark result.
export const IGNORED = [/\.md$/, /^(?:crates|languages)\/[^/]+\/tests\//]

const NOT_LIB = ['bin', 'bench', 'test', 'example', 'custom-build']

// A module declaration with its outer attributes, for example
// `#[path = "../corpus.rs"] mod corpus;`. Inline modules (`mod a { ... }`)
// have no file.
const MOD_RE = /((?:#\[[^\]]*\]\s*)*)(?:pub(?:\([^)]*\))?\s+)?mod\s+([A-Za-z_][A-Za-z0-9_]*)\s*;/g
const PATH_RE = /#\[\s*path\s*=\s*"([^"]+)"\s*\]/
const INCLUDE_RE = /include_(?:str|bytes)!\s*\(\s*"([^"]+)"\s*\)/g

/**
 * Finds the files that a crate root uses: the root, the module files that it
 * declares, recursively, and the files that they include.
 *
 * The module files follow the rules of rustc. A `#[path]` attribute is
 * relative to the directory of the declaring file. Without it, a crate root,
 * a `mod.rs` file, or a file loaded with `#[path]` declares its modules in its
 * own directory, and another file `a.rs` declares them in `a/`.
 *
 * @param {string} src The absolute path of the crate root.
 * @param {(path: string) => string} readFile Reads a file.
 * @param {(path: string) => boolean} [exists] Checks whether a file exists.
 * @returns {Map<string, string>} The text of each file, by absolute path.
 *   Included files have the text `''`: they declare no modules.
 */
export function moduleFiles(src, readFile, exists = existsSync) {
  const files = new Map()
  const visit = (file, ownsDir) => {
    if (files.has(file)) return
    const text = readFile(file)
    files.set(file, text)
    for (const match of text.matchAll(INCLUDE_RE)) {
      const included = resolve(dirname(file), match[1])
      if (!files.has(included)) files.set(included, '')
    }
    const dir = ownsDir ? dirname(file) : join(dirname(file), basename(file, '.rs'))
    for (const match of text.matchAll(MOD_RE)) {
      const path = PATH_RE.exec(match[1])?.[1]
      if (path) {
        visit(resolve(dirname(file), path), true)
        continue
      }
      const flat = join(dir, `${match[2]}.rs`)
      const nested = join(dir, match[2], 'mod.rs')
      if (exists(flat)) {
        visit(flat, false)
      } else if (exists(nested)) {
        visit(nested, true)
      } else {
        throw new Error(`Cannot find the module ${match[2]} of ${file}`)
      }
    }
  }
  visit(src, true)
  return files
}

/**
 * Track all targets so changes confined to examples and local benchmarks
 * can be excluded. The build script affects every benchmark.
 *
 * @param {object[]} packages The workspace packages, from
 *   `workspacePackages` in cargo-changes.mjs.
 * @param {(path: string) => string} readFile Reads a file by absolute path.
 * @param {string} [root] The workspace root.
 * @param {(path: string) => boolean} [exists] Checks whether a file exists.
 * @returns {Map<string, { files: Set<string>, deps: Set<string> }>} For each
 *   target, by name: `files` are the files that it uses, relative to the root.
 *   `deps` are the names of the workspace packages that it uses, directly or
 *   through normal and build dependencies.
 */
export function benchmarkTargets(packages, readFile, root = ROOT, exists = existsSync) {
  const rel = (path) => relative(root, path).split(sep).join('/')
  const byName = new Map(packages.map((pkg) => [pkg.name, pkg]))
  const pkg = byName.get(PACKAGE)
  if (!pkg) throw new Error(`The package ${PACKAGE} was not found`)
  const closure = (names) => {
    const seen = new Set()
    const stack = [...names]
    while (stack.length) {
      const name = stack.pop()
      if (seen.has(name)) continue
      seen.add(name)
      for (const dep of byName.get(name).dependencies) {
        if (dep.path && dep.kind !== 'dev' && byName.has(dep.name)) stack.push(dep.name)
      }
    }
    return seen
  }
  // The identifier that a target uses to name a workspace dependency.
  const ident = (dep) => {
    const lib = byName.get(dep.name).targets.find((target) => !target.kind.some((kind) => NOT_LIB.includes(kind)))
    return (dep.rename ?? lib?.name ?? dep.name).replaceAll('-', '_')
  }
  const workspaceDeps = pkg.dependencies.filter((dep) => dep.path && byName.has(dep.name))
  for (const name of TARGETS) {
    if (!pkg.targets.some((t) => t.name === name && t.kind.includes('bench'))) {
      throw new Error(`The package ${PACKAGE} has no bench target ${name}`)
    }
  }
  const targets = new Map()
  for (const target of pkg.targets) {
    if (target.kind.includes('custom-build')) continue
    const files = moduleFiles(target.src_path, readFile, exists)
    const text = [...files.values()].join('\n')
    const direct = workspaceDeps.filter((dep) => new RegExp(`\\b${ident(dep)}\\b`).test(text)).map((dep) => dep.name)
    targets.set(target.name, { files: new Set([...files.keys()].map(rel)), deps: closure(direct) })
  }
  // build.rs embeds these sources, including Markdown files normally ignored by CI.
  for (const { target, path } of benchmarkInputs(readFile(resolve(root, pkg.dir, 'corpus.tsv')))) {
    targets.get(target).files.add(path)
  }
  return targets
}

/**
 * Selects the targets to benchmark.
 *
 * @param {object} input
 * @param {string[]} input.files Changed file paths, relative to the root.
 * @param {object[]} input.packages The workspace packages, from
 *   `workspacePackages` in cargo-changes.mjs.
 * @param {Map<string, { files: Set<string>, deps: Set<string> }>}
 *   input.targets The targets, from `benchmarkTargets`.
 * @param {{ base: string, head: string }} [input.manifest] The root
 *   `Cargo.toml`, when it changed.
 * @param {{ base: string, head: string }} [input.lock] `Cargo.lock`, when it
 *   changed.
 * @param {boolean} [input.all] Select every target.
 * @param {(message: string) => void} [input.log]
 * @returns {string[]} The names of the targets to benchmark, in the order of
 *   TARGETS.
 */
export function selectBenchmarks({ files, packages, targets, manifest, lock, all = false, log = () => {} }) {
  if (all) return TARGETS

  const relevant = files.filter((file) => !IGNORED.some((pattern) => pattern.test(file)))
  const global = relevant.find((file) => ALL_FILES.includes(file) || ALL_PREFIXES.some((p) => file.startsWith(p)))
  if (global) {
    log(`Every benchmark is affected by ${global}`)
    return TARGETS
  }

  // Shared benchmark files can affect every target. Files owned by an
  // individual target affect only the targets that use them.
  const pkg = packages.find((p) => p.name === PACKAGE)
  const used = new Set([...targets.values()].flatMap((target) => [...target.files]))
  const inPackage = (file) =>
    file.startsWith(`${pkg.dir}/`) &&
    !packages.some((p) => p !== pkg && p.dir.length > pkg.dir.length && file.startsWith(`${p.dir}/`))
  const own = relevant.filter(inPackage)
  const unused = own.find((file) => !used.has(file))
  if (unused) {
    log(`Every benchmark is affected by ${unused}`)
    return TARGETS
  }

  const result = changedPackages({ files: relevant.filter((file) => !inPackage(file)), packages, manifest, lock })
  if (result.all) {
    log(`Every benchmark is affected: ${result.all}`)
    return TARGETS
  }
  const ownDeps = result.changed.get(PACKAGE) ?? result.devChanged.get(PACKAGE)
  if (ownDeps) {
    log(`Every benchmark is affected by the dependencies of ${PACKAGE}: ${ownDeps}`)
    return TARGETS
  }

  return TARGETS.filter((name) => {
    const target = targets.get(name)
    // A target can include a file owned by another package.
    const file = files.find((f) => target.files.has(f))
    const dep = [...target.deps].sort().find((d) => result.changed.has(d))
    const cause = file ?? (dep && `${dep} (${result.changed.get(dep)})`)
    log(cause ? `${name}: affected by ${cause}` : `${name}: not affected`)
    return Boolean(cause)
  })
}

function parseArgs(argv) {
  const options = { base: 'HEAD^1', all: false }
  for (let i = 0; i < argv.length; i++) {
    if (argv[i] === '--all') {
      options.all = true
    } else if (argv[i] === '--base' && i + 1 < argv.length) {
      options.base = argv[++i]
    } else {
      throw new Error(`Unknown argument: ${argv[i]}`)
    }
  }
  return options
}

function main() {
  const packages = workspacePackages()
  if (process.argv[2] === '--features') {
    const names = process.argv.slice(3).filter(arg => arg !== '--bench')
    console.log(buildFeatures(packages.find(pkg => pkg.name === PACKAGE), names))
    return
  }
  const options = parseArgs(process.argv.slice(2))
  const targets = benchmarkTargets(packages, (path) => readFileSync(path, 'utf8'))
  let changes = { files: [] }
  if (!options.all) {
    changes = readChanges(options.base)
    console.log(`Changed files:\n${changes.files.map((file) => `  ${file}`).join('\n') || '  (none)'}`)
  }

  const benches = selectBenchmarks({ ...changes, packages, targets, all: options.all, log: console.log })
  const line = `bench-args=${benches.map((name) => `--bench ${name}`).join(' ')}`
  console.log(`Outputs:\n  ${line}`)
  if (process.env.GITHUB_OUTPUT) {
    appendFileSync(process.env.GITHUB_OUTPUT, `${line}\n`)
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main()
}
