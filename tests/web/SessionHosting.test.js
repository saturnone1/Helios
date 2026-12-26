// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
import { mount } from '@vue/test-utils'
import { reactive } from 'vue'
import { describe, expect, it } from 'vitest'
import SessionHosting from '../../src_assets/common/assets/web/configs/tabs/SessionHosting.vue'

describe('Sunshine sign-in screen settings', () => {
  for (const platform of ['linux', 'windows']) {
    it(`edits the same portable policy on ${platform}`, async () => {
      const config = reactive({ session_host_prelogin: 'enabled', session_host_poll_ms: 250, session_host_retry_ms: 5000, session_host_seat: '' })
      const wrapper = mount(SessionHosting, { props: { config, platform, managed: true } })
      await wrapper.get('#session_host_prelogin').setValue(false)
      expect(config.session_host_prelogin).toBe('disabled')
      await wrapper.get('#session_host_poll_ms').setValue('1000')
      await wrapper.get('#session_host_retry_ms').setValue('2000')
      expect(config.session_host_poll_ms).toBe(1000)
      expect(config.session_host_retry_ms).toBe(2000)
      expect(wrapper.get('details').attributes('open')).toBeUndefined()
      expect(wrapper.find('#session_host_seat').exists()).toBe(platform === 'linux')
      expect(wrapper.find('#session_host_stop_ms').exists()).toBe(platform === 'linux')
      if (platform === 'linux') {
        await wrapper.get('#session_host_stop_ms').setValue('1500')
        expect(config.session_host_stop_ms).toBe(1500)
      }
      expect(wrapper.text()).toContain('현재 로그인 화면에 연결 중이라면')
    })
  }
  it('reports the missing installed service without claiming it is active', () => {
    const wrapper = mount(SessionHosting, { props: { config: {}, platform: 'linux', managed: false } })
    expect(wrapper.get('[role="status"]').text()).toContain('설치 프로그램')
    expect(wrapper.text()).not.toContain('관리하고 있습니다')
  })
  it('does not offer unsupported platforms a working switch', () => {
    const wrapper = mount(SessionHosting, { props: { config: {}, platform: 'macos', managed: false } })
    expect(wrapper.find('#session_host_prelogin').exists()).toBe(false)
  })
})
