// Values the server holds for the site's `server` secret sources: read from a
// file, a directory with a file per secret (a mounted Kubernetes or Docker
// secret), the environment, or a command, and only ever handed to the people
// they belong to (see `serverSecretsFor`).

import { execFile } from 'node:child_process'
import { readFile, stat } from 'node:fs/promises'
import { join } from 'node:path'

import { parse } from 'yaml'

import type { SecretProvider } from './access'

export interface SecretReader {
  /** What it has of `names`. */
  read(names: string[]): Promise<Record<string, string>>
}

const NAME = /^[A-Z][A-Z0-9_]*$/

/** `NAME: value` as YAML or JSON, or `NAME=value` lines. */
export function parseValues(content: string, dotenv = false): Record<string, string> {
  if (!dotenv) {
    try {
      const parsed: unknown = parse(content)
      if (parsed && typeof parsed === 'object' && !Array.isArray(parsed))
        return Object.fromEntries(
          Object.entries(parsed).flatMap(([k, v]) =>
            typeof v === 'string' || typeof v === 'number' ? [[k, String(v)]] : [],
          ),
        )
    } catch {
      // Not YAML: `.env` lines, then.
    }
  }
  const out: Record<string, string> = {}
  for (const raw of content.split('\n')) {
    const line = raw.trim().replace(/^export\s+/, '')
    if (!line || line.startsWith('#')) continue
    const eq = line.indexOf('=')
    if (eq < 1) continue
    const value = line.slice(eq + 1).trim()
    out[line.slice(0, eq).trim()] = /^(["']).*\1$/.test(value) ? value.slice(1, -1) : value
  }
  return out
}

const pick = (values: Record<string, string>, names: string[]) =>
  Object.fromEntries(names.flatMap((n) => (values[n] === undefined ? [] : [[n, values[n]]])))

/** A file, read again whenever it changes. */
function fileReader(path: string): SecretReader {
  let cached: { mtime: number; values: Record<string, string> } | undefined
  return {
    async read(names) {
      const { mtimeMs } = await stat(path)
      if (cached?.mtime !== mtimeMs)
        cached = { mtime: mtimeMs, values: parseValues(await readFile(path, 'utf8'), path.endsWith('.env')) }
      return pick(cached.values, names)
    },
  }
}

/** One file per secret, named after it; read each time, so a rotated secret shows at once. */
function dirReader(dir: string): SecretReader {
  return {
    async read(names) {
      const found = await Promise.all(
        names
          .filter((n) => NAME.test(n))
          .map(async (n) => [n, await readFile(join(dir, n), 'utf8').catch(() => null)] as const),
      )
      return Object.fromEntries(found.flatMap(([n, v]) => (v === null ? [] : [[n, v.replace(/\r?\n$/, '')]])))
    },
  }
}

function envReader(prefix: string, env: NodeJS.ProcessEnv): SecretReader {
  return {
    async read(names) {
      return Object.fromEntries(names.flatMap((n) => (env[prefix + n] === undefined ? [] : [[n, env[prefix + n]!]])))
    },
  }
}

/**
 * A command, run once with every name the site uses on its stdin and
 * remembered until the server restarts: secret managers count their calls.
 * A failed run is tried again on the next request.
 */
function execReader(argv: string[], everything: string[]): SecretReader {
  let values: Promise<Record<string, string>> | undefined
  const run = () =>
    new Promise<Record<string, string>>((resolve, reject) => {
      const [program, ...args] = argv
      if (!program) return reject(new Error('`exec` needs a command'))
      const child = execFile(program, args, { maxBuffer: 1 << 20, timeout: 30_000 }, (error, stdout) =>
        error ? reject(error) : resolve(parseValues(stdout)),
      )
      child.stdin?.end(`${everything.join('\n')}\n`)
    })
  return {
    async read(names) {
      values ??= run().catch((error: unknown) => {
        values = undefined
        throw error
      })
      return pick(await values, names)
    },
  }
}

/** `everything`: every secret name the site uses, for commands that want them all at once. */
export function readerFor(
  provider: SecretProvider,
  everything: string[],
  env: NodeJS.ProcessEnv = process.env,
): SecretReader | null {
  if (provider.file) return fileReader(provider.file)
  if (provider.dir) return dirReader(provider.dir)
  if (provider.env !== undefined) return envReader(provider.env, env)
  if (provider.exec?.length) return execReader(provider.exec, everything)
  return null
}

/** `/api/trips/<slug>/secrets`. */
export function secretsRoute(path: string): string | null {
  const match = /^\/api\/trips\/([^/]+)\/secrets$/.exec(path)
  return match?.[1] ? decodeURIComponent(match[1]) : null
}
