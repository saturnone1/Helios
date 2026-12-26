import { mount, flushPromises } from '@vue/test-utils'
import { afterEach, describe, expect, it, vi } from 'vitest'
vi.mock('../../src_assets/common/assets/web/Navbar.vue', () => ({ default: { template: '<div />' } }))
vi.mock('../../src_assets/common/assets/web/ResourceCard.vue', () => ({ default: { template: '<div />' } }))
import Home from '../../src_assets/common/assets/web/Home.vue'

/** @brief Mount the home page with only local APIs available, including individual failures. */
async function mountHome({ permissions = [], logs = '', failures = [], omitPermissions = false } = {}) {
  vi.stubGlobal('fetch', vi.fn(async url => {
    if (failures.includes(url)) throw new Error('local endpoint unavailable')
    if (url === './api/config') return { ok: true, json: async () => ({ version: '2026.927.1200' }) }
    if (url === './api/permissions') return { ok: true, json: async () => omitPermissions ? {} : { permissions } }
    if (url === './api/logs') return { ok: true, text: async () => logs }
    throw new Error(`Unexpected outbound request: ${url}`)
  }))
  const wrapper = mount(Home, { global: { mocks: { $t: key => key }, stubs: { RouterLink: true } } })
  await flushPromises()
  return wrapper
}
afterEach(() => vi.unstubAllGlobals())
describe('closed-network desktop home', () => {
  it('shows the installed version and contacts local APIs only', async () => {
    const wrapper = await mountHome()
    expect(wrapper.vm.checkStatus).toBe('index.check_passed')
    expect(wrapper.text()).toContain('2026.927.1200')
    expect(wrapper.text()).toContain('index.pair_instructions')
    expect(fetch.mock.calls.map(([url]) => url).sort()).toEqual(['./api/config', './api/logs', './api/permissions'])
    expect(wrapper.findAll('a[href^="http"]').length).toBe(0)
    wrapper.unmount()
  })
  it('shows only denied required permissions, excluding permissions checked on use', async () => {
    const wrapper = await mountHome({ permissions: [
      { id: 'screen', status: 'denied', required: true },
      { id: 'input', status: 'granted', required: true },
      { id: 'network', status: 'on_use', required: true },
      { id: 'notifications', status: 'denied', required: false },
    ] })
    expect(wrapper.vm.missingPermissions.map(p => p.id)).toEqual(['screen'])
    expect(wrapper.text()).toContain('index.permissions_missing_title')
    wrapper.unmount()
  })
  it('keeps fatal startup errors visible without online diagnostics', async () => {
    const wrapper = await mountHome({ logs: '[time] Info: ready\n[time] Fatal: capture unavailable\n[time] Fatal: input unavailable' })
    expect(wrapper.vm.checkStatus).toBe('index.attention')
    expect(wrapper.findAll('.alert-danger li')).toHaveLength(2)
    expect(wrapper.text()).toContain('capture unavailable')
    wrapper.unmount()
  })
  it.each(['./api/config', './api/permissions', './api/logs'])('preserves the page when %s fails', async endpoint => {
    const wrapper = await mountHome({ failures: [endpoint] })
    expect(wrapper.text()).toContain('index.pair_instructions')
    expect(wrapper.vm.checkStatus).toBe('index.check_unavailable')
    expect(fetch).toHaveBeenCalledTimes(3)
    wrapper.unmount()
  })
  it('handles older hosts without a permissions array', async () => {
    const wrapper = await mountHome({ omitPermissions: true })
    expect(wrapper.vm.missingPermissions).toEqual([])
    wrapper.unmount()
  })
})
