import { afterEach, describe, expect, it, vi } from 'vitest'

import { PackingStore } from './packing'

afterEach(() => vi.unstubAllGlobals())

describe('PackingStore', () => {
  it('shows a tick at once and keeps it once the server takes it', async () => {
    vi.stubGlobal('fetch', async () => Response.json({ ticks: { 'passport|alex': { packed: true, at: 1 } } }))
    const store = new PackingStore('japan', () => {})
    store.set('passport', 'alex', true)
    expect(store.packed('passport', 'alex')).toBe(true)
    await store.sync()
    expect(store.packed('passport', 'alex')).toBe(true)
  })

  it('puts a tick back when the server is out of reach', async () => {
    vi.stubGlobal('fetch', async () => {
      throw new TypeError('Failed to fetch')
    })
    const store = new PackingStore('japan', () => {})
    store.set('passport', 'alex', true)
    expect(store.packed('passport', 'alex')).toBe(true)
    await store.sync()
    expect(store.packed('passport', 'alex')).toBe(false)
  })
})
