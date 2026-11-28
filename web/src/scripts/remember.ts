// "Remember on this device" for vaults: each password is kept encrypted with
// an AES-GCM key this browser makes and can't hand out (non-extractable), both
// in IndexedDB. A copy of the storage doesn't read back a password, and script
// on another site can't reach it; forgetting drops the key and with it every
// password it locked.

/** Where the key and the encrypted passwords live: IndexedDB, or a Map in tests. */
export interface KeyStore {
  get(key: string): Promise<unknown>
  put(key: string, value: unknown): Promise<void>
  clear(): Promise<void>
}

interface Locked {
  iv: Uint8Array
  data: ArrayBuffer
}

const DB = 'taac-vaults'
const STORE = 'remembered'
const KEY = 'key'
const PREFIX = 'vault:'

function request<T>(req: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    req.onsuccess = () => resolve(req.result)
    req.onerror = () => reject(req.error)
  })
}

/** The browser's IndexedDB; throws where there is none (private windows on some browsers). */
export function idbStore(): KeyStore {
  const open = () => {
    const req = indexedDB.open(DB, 1)
    req.onupgradeneeded = () => req.result.createObjectStore(STORE)
    return request(req)
  }
  const run = async <T>(mode: IDBTransactionMode, act: (s: IDBObjectStore) => IDBRequest<T>) => {
    const db = await open()
    try {
      return await request(act(db.transaction(STORE, mode).objectStore(STORE)))
    } finally {
      db.close()
    }
  }
  return {
    get: (key) => run('readonly', (s) => s.get(key)),
    put: async (key, value) => void (await run('readwrite', (s) => s.put(value, key))),
    clear: async () => void (await run('readwrite', (s) => s.clear())),
  }
}

export function remembered(store: KeyStore) {
  const key = async (create: boolean): Promise<CryptoKey | null> => {
    const found = (await store.get(KEY)) as CryptoKey | undefined
    if (found || !create) return found ?? null
    const made = await crypto.subtle.generateKey({ name: 'AES-GCM', length: 256 }, false, ['encrypt', 'decrypt'])
    await store.put(KEY, made)
    return made
  }
  return {
    /** Keeps `password` for vault `id`. */
    async save(id: string, password: string) {
      const iv = crypto.getRandomValues(new Uint8Array(12))
      const data = await crypto.subtle.encrypt(
        { name: 'AES-GCM', iv },
        (await key(true))!,
        new TextEncoder().encode(password),
      )
      await store.put(PREFIX + id, { iv, data } satisfies Locked)
    },
    /** The password kept for vault `id`, if any. */
    async load(id: string): Promise<string | null> {
      const locked = (await store.get(PREFIX + id)) as Locked | undefined
      const k = locked && (await key(false))
      if (!locked || !k) return null
      try {
        return new TextDecoder().decode(
          await crypto.subtle.decrypt({ name: 'AES-GCM', iv: locked.iv as BufferSource }, k, locked.data),
        )
      } catch {
        return null
      }
    },
    /** Forgets every password, and the key. */
    forget: () => store.clear(),
  }
}
