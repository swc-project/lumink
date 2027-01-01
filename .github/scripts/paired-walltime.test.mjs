import assert from 'node:assert/strict'
import test from 'node:test'

import { TARGETS, benchmarkInputs, buildFeatures } from './codspeed-changes.mjs'
import { compare, measurePairs, parseRounds, parseTargets, planCases, render, shardPlan } from './paired-walltime.mjs'

test('variants and scanners share targets but keep distinct input identities', () => {
  const languages = ['typescript', 'tsx', 'javascript', 'jsx', 'json', 'jsonc', 'markdown', 'css', 'angular-html']
  const rows = languages.map((language) => `${language}\tlarge\tinputs/example.${language}`)
  const inputs = benchmarkInputs(['language\tsize\tpath', ...rows].join('\r\n'))
  assert.deepEqual(inputs.map((input) => input.language), languages)
  assert.deepEqual(inputs.map((input) => input.target), [...Array(6).fill('typescript'), 'markdown', 'scanners', 'scanners'])
  assert.equal(inputs[5].path, 'inputs/example.jsonc')
})

test('selection keeps an empty diff distinct from an explicit all-target run', () => {
  assert.deepEqual(parseTargets(''), [])
  assert.deepEqual(parseTargets('all'), TARGETS)
  assert.deepEqual(parseTargets('typescript, go,go'), ['go', 'typescript'])
  assert.throws(() => parseTargets('go,unknown'))
  assert.equal(parseRounds(), 6)
  assert.equal(parseRounds('2'), 2)
  for (const value of ['0', '-2', '3', '2.5', 'bad']) assert.throws(() => parseRounds(value))
})

test('only common cases with identical input bytes get paired', () => {
  const inventory = (items) => new Map(items.map(([id, hash]) => [`go/${id}`, { target: 'go', id, hash }]))
  const plan = planCases(
    inventory([['small', 'a'], ['large', 'b'], ['removed', 'c']]),
    inventory([['small', 'a'], ['large', 'd'], ['added', 'e']]),
  )
  assert.deepEqual(plan.benchmarks, [{ target: 'go', id: 'small', base: [], head: [] }])
  assert.deepEqual(plan.changed_inputs, ['large'])
  assert.deepEqual(plan.base_only, ['removed'])
  assert.deepEqual(plan.head_only, ['added'])
})

test('a shard contains complete pairs and each difference appears once', () => {
  const plan = {
    benchmarks: Array.from({ length: 11 }, (_, id) => ({ target: 'go', id, base: [], head: [] })),
    base_only: ['old'], head_only: ['new', 'also-new'], changed_inputs: ['edited'],
  }
  const shards = [1, 2, 3].map(i => shardPlan(plan, i, 3))
  assert.deepEqual(shards.map(s => s.benchmarks.length), [4, 4, 3])
  for (const group of Object.keys(plan)) {
    const joined = shards.flatMap(s => s[group])
    assert.equal(joined.length, plan[group].length)
    assert.deepEqual(new Set(joined), new Set(plan[group]))
  }
  assert.deepEqual(shardPlan(plan, 1, 1), plan)
  assert.throws(() => shardPlan(plan, 0, 3))
  assert.throws(() => shardPlan(plan, 4, 3))
})

test('each build selects the features declared in its own revision', () => {
  const pkg = { targets: ['go', 'scanners'].map(name => ({ name, kind: ['bench'], 'required-features': ['codspeed', name] })) }
  assert.equal(buildFeatures(pkg, ['go']), 'codspeed,go')
  assert.equal(buildFeatures(pkg, ['go', 'scanners']), 'codspeed,go,scanners')
  pkg.targets[0]['required-features'] = ['codspeed']
  assert.equal(buildFeatures(pkg, ['go']), 'codspeed')
})

test('each pair runs back to back and both binaries go first equally often', () => {
  const cases = ['a', 'b'].map((id) => ({ target: 'go', id, base: [], head: [] }))
  const order = []
  measurePairs(cases, 2, (side, target, id) => order.push(`${side}/${target}/${id}`))
  assert.deepEqual(order, [
    'base/go/a', 'head/go/a', 'base/go/b', 'head/go/b',
    'head/go/a', 'base/go/a', 'head/go/b', 'base/go/b',
  ])
  assert.deepEqual(cases[0].base, [1, 6])
  assert.deepEqual(cases[0].head, [2, 5])
})

test('the median paired ratio decides magnitude and every round must agree', () => {
  // The ratio of the two medians is below 2%, but the median of the ratios is 3%.
  const result = compare({ base: [100, 1000], head: [105, 1010] })
  assert.equal(result.ratio, 1.03)
  assert.equal(result.verdict, 'slower')
  const base = [100, 100, 100, 100]
  assert.equal(compare({ base, head: [98, 98, 98, 98] }).verdict, 'faster')
  assert.equal(compare({ base, head: [102, 102, 102, 102] }).verdict, 'slower')
  assert.equal(compare({ base, head: [110, 110, 99, 110] }).verdict, 'unchanged')
  assert.equal(compare({ base, head: [90, 90, 90, 100] }).verdict, 'unchanged')
  assert.equal(compare({ base, head: [99, 99, 99, 90] }).verdict, 'unchanged')
  assert.throws(() => compare({ base, head: [98] }))
})

test('the summary distinguishes skipped inputs from measurements and lists only consistent changes', () => {
  const summary = render({
    environment: { arch: 'x86_64', logical_cpus: 4 },
    targets: ['go'], rounds: 2, threshold: 0.02, warm_up_seconds: 1, measurement_seconds: 2,
    base_only: [], head_only: [], changed_inputs: ['changed-sample'],
    benchmarks: [
      { id: 'steady', base: [1000, 1000], head: [900, 900] },
      { id: 'noisy', base: [1000, 1000], head: [900, 1100] },
    ],
  })
  assert.match(summary, /1 faster/)
  assert.match(summary, /steady.*-10\.00%/)
  assert.match(summary, /changed-sample/)
  assert.doesNotMatch(summary, /noisy/)
})
