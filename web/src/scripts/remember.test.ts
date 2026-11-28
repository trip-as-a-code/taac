import { describe, expect, it } from 'vitest'

import { remembered, type KeyStore } from './remember'

function memory(): KeyStore & { values: Map<string, unknown> } {
  const values = new Map<string, unknown>()
  return {
    values,
    get: async (key) => values.get(key),
    put: async (key, value) => void values.set(key, value),
    clear: async () => values.clear(),
  }
}

describe('remembered vault passwords', () => {
  it('keeps a password only as ciphertext, under a key that can’t be exported', async () => {
    const store = memory()
    const vaults = remembered(store)
    await vaults.save('duo', 'correct horse')

    const key = store.values.get('key') as CryptoKey
    expect(key.extractable).toBe(false)
    await expect(crypto.subtle.exportKey('raw', key)).rejects.toThrow()
    const kept = store.values.get('vault:duo') as { data: ArrayBuffer }
    expect(new TextDecoder().decode(kept.data)).not.toContain('correct horse')

    expect(await vaults.load('duo')).toBe('correct horse')
    expect(await vaults.load('other')).toBeNull()
  })

  it('forgets every password at once', async () => {
    const store = memory()
    const vaults = remembered(store)
    await vaults.save('duo', 'correct horse')
    await vaults.forget()
    expect(await vaults.load('duo')).toBeNull()
    expect(store.values.size).toBe(0)
  })
})
