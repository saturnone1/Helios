// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
import { apiFetch } from './fetch_utils'

/** Read the generation from the authenticated, uncached process endpoint. */
async function generation() {
  const response = await apiFetch('./api/process-generation', {cache: 'no-store', signal: AbortSignal.timeout(1000)})
  if (!response.ok) return null
  const body = await response.json()
  return typeof body.generation === 'string' && body.generation.length > 0 ? body.generation : null
}

/** Return a verified restart or the localized reason verification failed. */
export async function verifyRestart() {
  let before
  try {
    before = await generation()
  } catch {
    return 'config.restart_unknown'
  }
  if (!before) return 'config.restart_unknown'
  try {
    const response = await apiFetch('./api/restart', {method: 'POST', signal: AbortSignal.timeout(4000)})
    if (!response.ok) return 'config.restart_refused'
  } catch {
    // Restart can terminate the connection before the POST response arrives.
  }
  let observed = false
  for (let attempt = 0; attempt < 20; attempt++) {
    try {
      const current = await generation()
      if (current && current !== before) return null
      if (current) observed = true
    } catch {
      // The listener may still be starting.
    }
    if (attempt < 19) await new Promise(resolve => setTimeout(resolve, 500))
  }
  return observed ? 'config.restart_timeout' : 'config.restart_unknown'
}
