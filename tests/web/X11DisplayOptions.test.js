// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
import { mount } from '@vue/test-utils'
import { reactive } from 'vue'
import { describe, expect, it } from 'vitest'
import X11DisplayOptions from '../../src_assets/common/assets/web/configs/tabs/audiovideo/X11DisplayOptions.vue'

describe('X11 display configuration', () => {
  function create(config) {
    return mount(X11DisplayOptions, { props: { config }, global: { stubs: { Checkbox: true } } })
  }

  it('keeps automatic resolution configurable and exposes disconnect restoration', async () => {
    const config = reactive({ dd_configuration_option: 'verify_only', dd_resolution_option: 'auto', dd_config_revert_on_disconnect: true })
    const wrapper = create(config)
    expect(wrapper.get('#dd_resolution_option').element.value).toBe('auto')
    expect(wrapper.find('#dd_config_revert_on_disconnect').exists()).toBe(true)
    await wrapper.get('#dd_resolution_option').setValue('disabled')
    expect(config.dd_resolution_option).toBe('disabled')
    await wrapper.get('#dd_configuration_option').setValue('disabled')
    expect(config.dd_configuration_option).toBe('disabled')
    expect(wrapper.find('#dd_resolution_option').exists()).toBe(false)
  })

  it('persists a user-supplied manual resolution without replacing it with a default', async () => {
    const config = { dd_configuration_option: 'verify_only', dd_resolution_option: 'manual', dd_manual_resolution: '1600x900' }
    const wrapper = create(config)
    expect(wrapper.get('#dd_manual_resolution').element.value).toBe('1600x900')
    await wrapper.get('#dd_manual_resolution').setValue('2560x1440')
    expect(config.dd_manual_resolution).toBe('2560x1440')
    expect(wrapper.get('label[for="dd_manual_resolution"]').exists()).toBe(true)
  })
})
