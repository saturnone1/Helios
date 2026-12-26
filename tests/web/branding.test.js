import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { describe, expect, it } from 'vitest'

import en from '../../src_assets/common/assets/web/public/assets/locale/en.json'
import ko from '../../src_assets/common/assets/web/public/assets/locale/ko.json'

const webRoot = resolve(process.cwd(), 'src_assets/common/assets/web')

describe('Helios display branding', () => {
  it.each(['Navbar.vue', 'NavbarSimple.vue'])('shows the Helios name and keeps the compatible logo path in %s', file => {
    const source = readFileSync(resolve(webRoot, file), 'utf8')

    expect(source).toContain('title="Helios"')
    expect(source).toContain('alt="Helios"')
    expect(source).toContain('src="/images/logo-sunshine-45.png"')
    expect(source).not.toContain('alt="Sunshine"')
  })

  it('uses Helios for the page title and favicon without renaming the served icon path', () => {
    const html = readFileSync(resolve(webRoot, 'index.html'), 'utf8')

    expect(html).toContain('<title>Helios</title>')
    expect(html).toContain('href="/images/sunshine.ico"')
  })

  it('uses Helios in English headings while keeping the protocol extension and OS-listed names', () => {
    expect(en.index.welcome).toBe('Hello, Helios!')
    expect(en.welcome.greeting).toBe('Welcome to Helios!')
    expect(en.troubleshooting.restart_sunshine).toBe('Restart Helios')
    expect(en.config.h263p_mode_desc).toContain('Sunshine codec extension')
    expect(en.troubleshooting.permission_local_network_help).toContain('Sunshine')
  })

  it('uses Helios in Korean headings while keeping the codec extension and OS-listed names', () => {
    expect(ko.index.welcome).toContain('Helios')
    expect(ko.welcome.greeting).toContain('Helios')
    expect(ko.troubleshooting.restart_sunshine).toContain('Helios')
    expect(ko.config.h263p_mode_desc).toContain('Sunshine')
    expect(ko.troubleshooting.permission_local_network_help).toContain('Sunshine')
  })

  it('ships the Helios tray state icons under the names the host serves', () => {
    for (const name of ['sunshine-playing', 'sunshine-pausing', 'sunshine-locked']) {
      const svg = readFileSync(resolve(webRoot, `public/images/${name}.svg`), 'utf8')
      expect(svg).toContain('aria-label="Helios"')
    }
  })
})
