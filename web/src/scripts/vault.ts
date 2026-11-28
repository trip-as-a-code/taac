// The KeePass secret sources open in this tab: decrypted in a Web Worker,
// kept in memory only (which outlives the site's page changes, not a reload),
// and, when asked to, remembered on the device encrypted (see `remember`).
// A vault that keeps another's password (`taac:vault:<id>`) opens that one too.

import { idbStore, remembered } from '@/scripts/remember'
import type { DecryptedEntry, DecryptedVault } from '@/scripts/vault-crypto'
import type { WorkerRequest, WorkerResponse } from '@/scripts/vault-worker'

/** A secret source as a trip's page describes it. */
export interface SourceInfo {
  id: string
  kind: 'kdbx' | 'server'
  /** Where a KeePass file is served. */
  url?: string
  label: string
  /** Usernames that may read it on this trip. */
  readers: string[]
}

const open = new Map<string, DecryptedVault>()
let worker: Worker | null = null
let nextId = 1
const pending = new Map<number, { resolve: (v: DecryptedVault) => void; reject: (e: Error) => void }>()

/** Fires `change` whenever a vault opens or everything locks. */
export const vaultEvents = new EventTarget()

function memory() {
  try {
    return remembered(idbStore())
  } catch {
    return null
  }
}

function getWorker(): Worker {
  if (!worker) {
    worker = new Worker(new URL('./vault-worker.ts', import.meta.url), { type: 'module' })
    worker.addEventListener('message', (event: MessageEvent<WorkerResponse>) => {
      const msg = event.data
      const req = pending.get(msg.id)
      if (!req) return
      pending.delete(msg.id)
      if (msg.ok) req.resolve(msg.vault)
      else req.reject(new Error(msg.error))
    })
  }
  return worker
}

function decrypt(buffer: ArrayBuffer, password: string): Promise<DecryptedVault> {
  const id = nextId++
  return new Promise((resolve, reject) => {
    pending.set(id, { resolve, reject })
    getWorker().postMessage({ id, buffer, password } satisfies WorkerRequest, [buffer])
  })
}

export function isOpen(id: string): boolean {
  return open.has(id)
}

/** The entry named `name` in the first open vault of `sources` that has it. */
export function entryOf(name: string, sources: SourceInfo[]): DecryptedEntry | null {
  for (const source of sources) {
    const entry = open.get(source.id)?.entries[name]
    if (entry) return entry
  }
  return null
}

/**
 * Opens `source` with `password`, then any vault it keeps the password of.
 * Throws when the password is wrong or the file can't be fetched.
 */
export async function unlock(source: SourceInfo, password: string, sources: SourceInfo[], remember = false) {
  if (!source.url) throw new Error(`${source.id} isn't a KeePass file`)
  const response = await fetch(source.url, { credentials: 'same-origin' })
  if (!response.ok) throw new Error(`HTTP ${response.status}`)
  const vault = await decrypt(await response.arrayBuffer(), password)
  open.set(source.id, vault)
  if (remember)
    await memory()
      ?.save(source.id, password)
      .catch(() => undefined)
  for (const [id, linked] of Object.entries(vault.linkedVaults)) {
    const other = sources.find((s) => s.id === id && s.kind === 'kdbx')
    if (other && !open.has(id)) await unlock(other, linked, sources).catch(() => undefined)
  }
  vaultEvents.dispatchEvent(new Event('change'))
}

/** Opens the vaults this device remembers, quietly. */
export async function restore(sources: SourceInfo[]) {
  const kept = memory()
  if (!kept) return
  for (const source of sources.filter((s) => s.kind === 'kdbx' && !open.has(s.id))) {
    const password = await kept.load(source.id).catch(() => null)
    if (password) await unlock(source, password, sources).catch(() => undefined)
  }
}

/** Closes every vault and forgets every remembered password (Lock, signing out). */
export async function lockAll() {
  open.clear()
  worker?.terminate()
  worker = null
  await memory()
    ?.forget()
    .catch(() => undefined)
  vaultEvents.dispatchEvent(new Event('change'))
}
