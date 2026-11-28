// KDBX4 decryption (kdbxweb, with hash-wasm's Argon2), shared by the Web
// Worker and the tests. An entry's title is a secret's name, its password the
// value, its attachments the files kept under that name.

import { DOMParser as XmlDomParser, XMLSerializer as XmlDomSerializer } from '@xmldom/xmldom'
import { argon2d, argon2id } from 'hash-wasm'
import * as kdbxweb from 'kdbxweb'

// kdbxweb 2.1.1 passes xmldom 0.7's removed `errorHandler` option when
// `globalThis.DOMParser` is absent (Web Workers and Node). Installing xmldom
// 0.9's classes on `globalThis` makes kdbxweb use the zero-argument constructor.
if (typeof globalThis.DOMParser === 'undefined') {
  globalThis.DOMParser = XmlDomParser as unknown as typeof DOMParser
}
if (typeof globalThis.XMLSerializer === 'undefined') {
  globalThis.XMLSerializer = XmlDomSerializer as unknown as typeof XMLSerializer
}

export const VAULT_LINK_PREFIX = 'taac:vault:'

export interface DecryptedEntry {
  value: string | null
  /** Files by name, as bytes (transferable from the worker). */
  attachments: Record<string, Uint8Array>
}

export interface DecryptedVault {
  entries: Record<string, DecryptedEntry>
  /** Other vaults' passwords by source id, from `taac:vault:<id>` entries. */
  linkedVaults: Record<string, string>
}

let argon2Ready = false

export function ensureArgon2() {
  if (argon2Ready) return
  argon2Ready = true
  // kdbxweb passes Argon2Type: 0 = Argon2d, 2 = Argon2id.
  kdbxweb.CryptoEngine.setArgon2Impl(
    async (
      password: ArrayBuffer,
      salt: ArrayBuffer,
      memory: number,
      iterations: number,
      length: number,
      parallelism: number,
      type: number,
    ): Promise<ArrayBuffer> => {
      const fn = type === 2 ? argon2id : argon2d
      const hash = await fn({
        password: new Uint8Array(password),
        salt: new Uint8Array(salt),
        memorySize: memory,
        iterations,
        hashLength: length,
        parallelism,
        outputType: 'binary',
      })
      const copy = new Uint8Array(hash.byteLength)
      copy.set(hash)
      return copy.buffer
    },
  )
}

function fieldValue(raw: string | kdbxweb.ProtectedValue | undefined): string | null {
  if (raw === undefined) return null
  if (typeof raw === 'string') return raw
  return raw.getText()
}

function walkGroup(group: kdbxweb.KdbxGroup, out: DecryptedVault) {
  for (const entry of group.entries) {
    const title = fieldValue(entry.fields.get('Title'))
    if (!title) continue

    const password = fieldValue(entry.fields.get('Password'))
    const valueField = fieldValue(entry.fields.get('Value'))
    const primary =
      (password && password.length > 0 ? password : null) ?? (valueField && valueField.length > 0 ? valueField : null)

    if (title.startsWith(VAULT_LINK_PREFIX)) {
      const id = title.slice(VAULT_LINK_PREFIX.length)
      if (id && primary) out.linkedVaults[id] = primary
      continue
    }

    const attachments: Record<string, Uint8Array> = {}
    for (const [name, bin] of entry.binaries.entries()) {
      const raw = bin && typeof bin === 'object' && 'value' in bin ? bin.value : bin
      if (raw instanceof kdbxweb.ProtectedValue) {
        attachments[name] = raw.getBinary()
      } else if (raw instanceof ArrayBuffer) {
        attachments[name] = new Uint8Array(raw)
      } else if (raw instanceof Uint8Array) {
        attachments[name] = raw
      }
    }

    out.entries[title] = { value: primary, attachments }
  }

  for (const sub of group.groups) walkGroup(sub, out)
}

/** Decrypts a `.kdbx` buffer with `password`, in this browser. */
export async function decryptKdbx(buffer: ArrayBuffer, password: string): Promise<DecryptedVault> {
  ensureArgon2()
  const credentials = new kdbxweb.Credentials(kdbxweb.ProtectedValue.fromString(password))
  const db = await kdbxweb.Kdbx.load(buffer, credentials)
  const out: DecryptedVault = { entries: {}, linkedVaults: {} }
  for (const group of db.groups) walkGroup(group, out)
  return out
}
