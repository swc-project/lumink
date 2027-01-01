// Adapted from SWC Next. The workflow copies this driver outside both
// checkouts, so each build resolves paths from its working directory.

import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { cpus, machine, release, tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { pathToFileURL } from 'node:url'

import { readChanges, workspacePackages } from './cargo-changes.mjs'
import { TARGETS, benchmarkInputs, benchmarkTargets, buildFeatures, selectBenchmarks } from './codspeed-changes.mjs'

const PACKAGE = 'lumink-benchmarks'
const THRESHOLD = 0.02
const WARM_UP = 1
const MEASUREMENT = 2

const read = (exe, args) =>
  execFileSync(exe, args, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'], maxBuffer: 64 * 1024 * 1024 })
const readJson = (path) => JSON.parse(readFileSync(path, 'utf8'))

export function parseRounds(value = '6') {
  const rounds = Number(value)
  assert(Number.isSafeInteger(rounds) && rounds > 0 && rounds % 2 === 0, 'Rounds must be a positive even integer')
  return rounds
}

export function parseTargets(spec = 'all') {
  if (spec === 'all') return TARGETS
  if (spec === '') return [] // An affected run can select no targets.
  const names = spec.split(',').map((name) => name.trim())
  for (const name of names) assert(TARGETS.includes(name), `Unknown benchmark target "${name}"`)
  return TARGETS.filter((name) => names.includes(name))
}

function select(base, spec = 'affected') {
  if (spec !== 'affected') return parseTargets(spec)
  const root = process.cwd()
  const packages = workspacePackages(root)
  const targets = benchmarkTargets(packages, (path) => readFileSync(path, 'utf8'), root)
  const changes = readChanges(base, root)
  return selectBenchmarks({ ...changes, packages, targets, log: console.error })
}

function build(binDir, targets) {
  const pkg = workspacePackages(process.cwd()).find((entry) => entry.name === PACKAGE)
  assert(pkg, `Missing package ${PACKAGE}`)
  const available = new Set(pkg.targets.filter((t) => t.kind.includes('bench')).map((t) => t.name))
  const names = targets.filter((name) => available.has(name))
  mkdirSync(binDir, { recursive: true })
  // Compare the actual bytes even when a sample moved between revisions.
  const inputs = benchmarkInputs(readFileSync(join(pkg.dir, 'corpus.tsv'), 'utf8'))
  const hashes = inputs.map(({ language, size, path }) => [
    `${language}/${size}`, createHash('sha256').update(readFileSync(path)).digest('hex'),
  ])
  writeFileSync(join(binDir, 'inputs.json'), JSON.stringify(hashes))
  if (!names.length) return

  // Plain cargo bench runs the embedded cases with ordinary Criterion.
  const messages = read('cargo', [
    'bench', '--locked', '-p', PACKAGE, '--no-default-features', '--features', buildFeatures(pkg, names), '--no-run', '--message-format=json',
    ...names.flatMap((name) => ['--bench', name]),
  ]).trim().split('\n').map((line) => JSON.parse(line))

  for (const name of names) {
    const artifact = messages.find((m) => m.executable && m.target?.name === name && m.target.kind.includes('bench'))
    assert(artifact, `Missing benchmark executable for ${name}`)
    copyFileSync(artifact.executable, join(binDir, name))
  }
}

function listCases(binary, filter) {
  if (!existsSync(binary)) return []
  const ids = read(binary, ['--bench', '--list']).split('\n')
    .map((line) => line.match(/^(.*): benchmark$/)?.[1]).filter(Boolean)
  assert(ids.length, `No Criterion cases listed by ${binary}`)
  return ids.filter((id) => id.includes(filter))
}

function inventory(dir, targets, filter) {
  const cases = new Map()
  if (!targets.length) return cases
  const hashes = new Map(readJson(join(dir, 'inputs.json')))
  for (const target of targets) {
    for (const id of listCases(join(dir, target), filter)) {
      const sample = id.split('/').slice(0, 2).join('/')
      const hash = hashes.get(sample)
      assert(hash, `Missing corpus entry for ${id}`)
      cases.set(`${target}/${id}`, { target, id, hash })
    }
  }
  return cases
}

// A stable ID can point at different sample bytes after a corpus update.
export function planCases(base, head) {
  const plan = { benchmarks: [], base_only: [], head_only: [], changed_inputs: [] }
  for (const [key, { id }] of base) {
    if (!head.has(key)) plan.base_only.push(id)
  }
  for (const [key, { target, id, hash }] of head) {
    if (!base.has(key)) plan.head_only.push(id)
    else if (base.get(key).hash !== hash) plan.changed_inputs.push(id)
    else plan.benchmarks.push({ target, id, base: [], head: [] })
  }
  return plan
}

// Split after matching both inventories so a pair always stays on one machine.
export function shardPlan(plan, index, count) {
  assert(Number.isSafeInteger(count) && Number.isSafeInteger(index) && index > 0 && index <= count, 'Invalid shard')
  return Object.fromEntries(Object.entries(plan).map(([group, entries]) => [
    group, entries.filter((_, i) => i % count === index - 1),
  ]))
}

// Each exact run gets an empty Criterion home. Reading only its new estimate
// avoids both stale results and scanning all previous measurements.
function measure(binary, id) {
  const home = mkdtempSync(join(tmpdir(), 'paired-walltime-'))
  try {
    execFileSync(binary, [
      '--bench', '--exact', id, '--noplot', '--warm-up-time', String(WARM_UP), '--measurement-time', String(MEASUREMENT),
    ], { env: { ...process.env, CRITERION_HOME: home }, stdio: ['ignore', 'ignore', 'pipe'] })
    const metadata = readdirSync(home, { recursive: true }).find((file) => file.endsWith('/new/benchmark.json'))
    assert(metadata, `Missing Criterion result for ${id}`)
    assert.equal(readJson(join(home, metadata)).full_id, id)
    const ns = readJson(join(home, dirname(metadata), 'estimates.json')).median.point_estimate
    assert(Number.isFinite(ns) && ns > 0, `Invalid Criterion median for ${id}`)
    return ns
  } finally {
    rmSync(home, { recursive: true })
  }
}

export function measurePairs(benchmarks, rounds, sample, log = () => {}) {
  if (!benchmarks.length) return
  for (let round = 1; round <= rounds; round++) {
    const order = round % 2 ? ['base', 'head'] : ['head', 'base']
    log(`Round ${round}/${rounds} (${order.join(' then ')})`)
    for (const bench of benchmarks) {
      for (const side of order) bench[side].push(sample(side, bench.target, bench.id))
      log(`  ${bench.id} ${formatChange(bench.head.at(-1) / bench.base.at(-1))}`)
    }
  }
}

function run(base, head, output) {
  const rounds = parseRounds(process.env.PAIRED_WALLTIME_ROUNDS)
  const targets = parseTargets(process.env.PAIRED_WALLTIME_TARGETS)
  const filter = process.env.PAIRED_WALLTIME_FILTER || ''
  const dirs = { base, head }
  const before = inventory(base, targets, filter)
  const after = inventory(head, targets, filter)
  assert(!targets.length || before.size || after.size, 'No benchmark matches the selected targets and filter')
  const shard = Number(process.env.PAIRED_WALLTIME_SHARD ?? 1)
  const shards = Number(process.env.PAIRED_WALLTIME_SHARDS ?? 1)
  const results = {
    shard, shards,
    schema_version: 1,
    base_sha: process.env.BASE_SHA,
    head_sha: process.env.HEAD_SHA,
    environment: {
      arch: machine(),
      cpu_model: cpus()[0]?.model,
      logical_cpus: cpus().length,
      os: `${process.platform} ${release()}`,
      runner_image: [process.env.ImageOS, process.env.ImageVersion].filter(Boolean).join(' '),
      rustc: read('rustc', ['--version']).trim(),
    },
    targets, filter, rounds,
    warm_up_seconds: WARM_UP,
    measurement_seconds: MEASUREMENT,
    threshold: THRESHOLD,
    ...shardPlan(planCases(before, after), shard, shards),
  }
  const sample = (side, target, id) => measure(join(dirs[side], target), id)
  measurePairs(results.benchmarks, rounds, sample, console.log)
  writeFileSync(output, `${JSON.stringify(results, null, 2)}\n`)
}

function median(values) {
  const sorted = [...values].sort((a, b) => a - b)
  const mid = Math.floor(sorted.length / 2)
  return sorted.length % 2 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2
}

export function compare({ base, head }, threshold = THRESHOLD) {
  assert(base.length && base.length === head.length, 'Expected complete pairs')
  const ratios = head.map((value, i) => value / base[i])
  const ratio = median(ratios)
  let verdict = 'unchanged'
  if (ratio >= 1 + threshold && ratios.every((r) => r > 1)) verdict = 'slower'
  if (ratio <= 1 - threshold && ratios.every((r) => r < 1)) verdict = 'faster'
  return { verdict, ratio, min: Math.min(...ratios), max: Math.max(...ratios) }
}

const formatChange = (ratio) => `${ratio >= 1 ? '+' : ''}${((ratio - 1) * 100).toFixed(2)}%`
const formatTime = (ns) => ns < 1e6 ? `${(ns / 1e3).toFixed(2)} µs` : `${(ns / 1e6).toFixed(3)} ms`
const code = (s) => '`' + s.replaceAll('`', "'").replaceAll('|', '\\|').replace(/\s+/g, ' ') + '`'

export function render(results) {
  const counts = { slower: 0, faster: 0, unchanged: 0 }
  const rows = []
  for (const bench of results.benchmarks) {
    const { verdict, ratio, min, max } = compare(bench, results.threshold)
    counts[verdict]++
    if (verdict === 'unchanged') continue
    rows.push([
      code(bench.id), formatTime(median(bench.base)), formatTime(median(bench.head)), formatChange(ratio),
      `${formatChange(min)} … ${formatChange(max)}`, verdict,
    ].join(' | '))
  }
  const env = results.environment
  const lines = [
    `## Paired wall time (${env.arch})`,
    '',
    `Base ${code(results.base_sha ?? 'unknown')} → head ${code(results.head_sha ?? 'unknown')}`,
    '',
    `${counts.slower} slower, ${counts.faster} faster, ${counts.unchanged} with no clear change.`,
    '',
    results.targets.length ? `Selected targets — ${results.targets.map(code).join(', ')}` : 'No targets were affected.',
    '',
  ]
  if (results.shards > 1) lines.push(`Shard ${results.shard} of ${results.shards}`, '')
  if (results.filter) lines.push(`Case filter — ${code(results.filter)}`, '')
  if (rows.length) lines.push(
    '| Case | Base median | Head median | Paired change | Range | Result |',
    '| --- | ---: | ---: | ---: | --- | --- |',
    ...rows.map((row) => `| ${row} |`), '',
  )
  for (const [label, ids] of [
    ['New cases', results.head_only], ['Removed cases', results.base_only], ['Changed inputs', results.changed_inputs],
  ]) {
    if (ids.length) lines.push(`### ${label} (skipped)`, '', ids.map(code).join(', '), '')
  }
  lines.push(
    '### Method', '',
    `Base and head alternate running first over ${results.rounds} rounds. ` +
      `Each measurement uses ${results.warm_up_seconds} s of warm-up and ` +
      `${results.measurement_seconds} s of sampling. The change is the median of the head/base ratios of Criterion medians. ` +
      `All rounds must agree on direction and the median change must reach ${results.threshold * 100}%. ` +
      'The artifact contains every pair in nanoseconds.',
    '',
    [env.cpu_model, `${env.logical_cpus} logical CPUs`, env.os, env.runner_image, env.rustc].filter(Boolean).join(' · '),
  )
  return lines.join('\n')
}

function main([command, ...args]) {
  if (command === 'select' && [1, 2].includes(args.length)) {
    parseRounds(process.env.PAIRED_WALLTIME_ROUNDS)
    console.log(select(...args).join(','))
  } else if (command === 'build' && args.length === 1) {
    build(resolve(args[0]), parseTargets(process.env.PAIRED_WALLTIME_TARGETS))
  } else if (command === 'run' && args.length === 3) {
    run(...args.map((arg) => resolve(arg)))
  } else if (command === 'render' && args.length === 1) {
    console.log(render(readJson(args[0])))
  } else {
    throw new Error('Expected select <base> [targets], build <dir>, run <base-dir> <head-dir> <results.json> or render <results.json>')
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main(process.argv.slice(2))
}
