import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

import { describe, expect, it } from 'vitest'

import { parseValues, readerFor, secretsRoute } from './secrets'

describe('secret readers', () => {
  it('reads YAML, JSON and .env', () => {
    expect(parseValues('PNR: ABC123\nDOOR: 4821\n')).toEqual({ PNR: 'ABC123', DOOR: '4821' })
    expect(parseValues('{"PNR": "ABC123"}')).toEqual({ PNR: 'ABC123' })
    expect(parseValues('export PNR="ABC 123"\n# note\nDOOR=4821', true)).toEqual({ PNR: 'ABC 123', DOOR: '4821' })
  })

  it('reads a mounted secret, a file, the environment and a command', async () => {
    const dir = mkdtempSync(join(tmpdir(), 'taac-secrets-'))
    mkdirSync(join(dir, 'mounted'))
    writeFileSync(join(dir, 'mounted/PNR'), 'ABC123\n')
    writeFileSync(join(dir, 'values.env'), 'DOOR=4821\n')
    const names = ['PNR', 'DOOR', '../escape']
    expect(await readerFor({ dir: join(dir, 'mounted') }, names)!.read(names)).toEqual({ PNR: 'ABC123' })
    expect(await readerFor({ file: join(dir, 'values.env') }, names)!.read(names)).toEqual({ DOOR: '4821' })
    expect(await readerFor({ env: 'T_' }, names, { T_PNR: 'from env' })!.read(names)).toEqual({ PNR: 'from env' })
    // The command answers for every name it's given, once.
    const exec = readerFor({ exec: ['sh', '-c', 'while read n; do echo "$n: v-$n"; done'] }, ['PNR', 'DOOR'])!
    expect(await exec.read(['DOOR'])).toEqual({ DOOR: 'v-DOOR' })
  })

  it('routes the endpoint', () => {
    expect(secretsRoute('/api/trips/japan/secrets')).toBe('japan')
    expect(secretsRoute('/api/trips/japan/links')).toBeNull()
  })
})
