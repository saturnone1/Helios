import { afterEach, describe, expect, it, vi } from 'vitest'
vi.mock('../../src_assets/common/assets/web/Navbar.vue', () => ({default: {template: '<div />'}}))

import Config from '../../src_assets/common/assets/web/Config.vue'
import Troubleshooting from '../../src_assets/common/assets/web/Troubleshooting.vue'
import Pin from '../../src_assets/common/assets/web/Pin.vue'

afterEach(() => { vi.useRealTimers(); vi.unstubAllGlobals() })

describe.each([
  ['settings', Config.methods.apply, 'restarted'],
  ['troubleshooting', Troubleshooting.methods.restart, 'restartPressed'],
])('%s restart', (_name, restart, successFlag) => {
  it.each([
    ['fast', null],
    ['refused', 'config.restart_refused'],
    ['lost before delivery', 'config.restart_timeout'],
    ['lost after delivery', null],
    ['health unavailable', 'config.restart_unknown'],
    ['old server', 'config.restart_unknown'],
  ])('verifies %s using the authenticated generation', async (scenario, expected) => {
    vi.useFakeTimers()
    let posts = 0
    vi.stubGlobal('fetch', vi.fn(async (url, options) => {
      expect(options.signal).toBeDefined()
      if (url === './api/restart') {
        posts++
        if (scenario.startsWith('lost')) throw new TypeError('network')
        return {ok: scenario !== 'refused', status: scenario === 'refused' ? 403 : 200}
      }
      expect(url).toBe('./api/process-generation')
      expect(options.cache).toBe('no-store')
      if (posts && scenario === 'health unavailable') throw new TypeError('network')
      const generation = posts && ['fast','lost after delivery'].includes(scenario) ? 'second' : 'first'
      return {ok: true, json: async () => scenario === 'old server' ? {} : {generation}}
    }))
    const state = {save: async () => true}
    const active = restart.call(state)
    await restart.call(state)
    await vi.runAllTimersAsync()
    await active
    expect(state[successFlag]).toBe(expected === null)
    expect(state.restartError).toBe(expected)
    expect(state.restarting).toBe(false)
    expect(posts).toBe(scenario === 'old server' ? 0 : 1)
  })
})

it('limits pairing refresh to one bounded request and permits the following refresh', async () => {
  let release
  const fetch = vi.fn((_url, options) => {
    expect(options.signal).toBeDefined()
    return new Promise(resolve => { release = () => resolve({ok:true,json:async () => ({pairings:[]})}) })
  })
  vi.stubGlobal('fetch',fetch)
  const state = {selectedPairingId:''}
  const first = Pin.methods.loadPendingPairings.call(state)
  await Pin.methods.loadPendingPairings.call(state)
  expect(fetch).toHaveBeenCalledTimes(1)
  release()
  await first
  const next = Pin.methods.loadPendingPairings.call(state)
  expect(fetch).toHaveBeenCalledTimes(2)
  release()
  await next
})

