import { describe, expect, it } from 'vitest'

import { secureResponse } from './headers'

const serve = (path: string, type: string, underProtection = true) =>
  secureResponse(new Response('x', { headers: { 'Content-Type': type } }), {
    https: true,
    noindex: true,
    path,
    underProtection,
  }).headers.get('Cache-Control')

describe('caching', () => {
  it('lets a CDN keep hashed assets, even on a site behind a password', () => {
    expect(serve('/_astro/page.Bx2KSkeL.js', 'text/javascript')).toBe('public, max-age=31536000, immutable')
  })

  it('keeps the icons for a day', () => {
    expect(serve('/favicon.svg', 'image/svg+xml')).toBe('public, max-age=86400')
    expect(serve('/icons/icon-192.png', 'image/png')).toBe('public, max-age=86400')
  })

  it('never lets a protected page be kept without asking', () => {
    expect(serve('/trips/x/', 'text/html; charset=utf-8')).toBe('private, no-cache')
    expect(serve('/trips/x/', 'text/html; charset=utf-8', false)).toBeNull()
  })
})
