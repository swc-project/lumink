import assert from 'node:assert/strict'
import test from 'node:test'

import { decideBaselineTargets, findLatestCompleteBaseline, hasCompleteBaselineJobs } from './codspeed-baseline.mjs'
import { TARGETS } from './codspeed-changes.mjs'

const simulation = { name: 'Profile performance (CPU simulation)', conclusion: 'success' }
const walltime = ['x86_64', 'arm64'].map((arch) => ({ name: `Measure walltime (${arch})`, conclusion: 'success' }))
const complete = [simulation, ...walltime]

test('a baseline requires successful simulation and both walltime measurements', () => {
  assert.equal(hasCompleteBaselineJobs(complete), true)
  for (const job of complete) {
    const others = complete.filter((other) => other !== job)
    assert.equal(hasCompleteBaselineJobs(others), false)
    for (const conclusion of ['skipped', 'failure']) {
      assert.equal(hasCompleteBaselineJobs([...others, { ...job, conclusion }]), false)
    }
  }
})

test('separate reports for one commit cannot replace a complete run', async () => {
  const baseline = await findLatestCompleteBaseline({
    runs: [
      { id: 1, event: 'push', head_sha: 'head', conclusion: 'success' },
      { id: 2, event: 'schedule', head_sha: 'head', conclusion: 'success' },
    ],
    fetchJobs: async (id) => (id === 1 ? [simulation] : walltime),
  })
  assert.equal(baseline, null)
  assert.deepEqual(decideBaselineTargets({ headSha: 'head', baseline }), TARGETS)
})

test('a failed refresh leaves the last complete run as the baseline', async () => {
  const baseline = await findLatestCompleteBaseline({
    runs: [
      { id: 2, event: 'schedule', head_sha: 'head', conclusion: 'failure' },
      { id: 1, event: 'workflow_dispatch', head_sha: 'base', conclusion: 'success' },
    ],
    fetchJobs: async () => complete,
  })
  assert.deepEqual(baseline, { sha: 'base', runId: 1 })
  const input = { headSha: 'head', baseline, isAncestor: () => true }
  assert.deepEqual(decideBaselineTargets({ ...input, selectAffected: () => ['lua'] }), TARGETS)
  assert.deepEqual(decideBaselineTargets({ ...input, selectAffected: () => [] }), [])
})

test('a successful retry prevents another refresh of the same commit', async () => {
  const baseline = await findLatestCompleteBaseline({
    runs: [{ id: 3, event: 'schedule', head_sha: 'head', conclusion: 'success' }],
    fetchJobs: async () => complete,
  })
  assert.deepEqual(decideBaselineTargets({ headSha: 'head', baseline }), [])
})
