// What git ignores here, as globs relative to the repository root: `.gitignore`,
// `.git/info/exclude` and the user's global excludes, so tools that don't read
// them (ESLint, Vitest) skip the same scratch files and extra checkouts. Empty
// without git, as in image builds.
import { execFileSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'

const root = fileURLToPath(new URL('..', import.meta.url))

export function gitIgnored() {
  try {
    const out = execFileSync('git', ['ls-files', '--others', '--ignored', '--exclude-standard', '--directory'], {
      cwd: root,
      encoding: 'utf8',
      stdio: ['ignore', 'pipe', 'ignore'],
    })
    return out
      .split('\n')
      .filter(Boolean)
      .map((path) => (path.endsWith('/') ? `${path}**` : path))
  } catch {
    return []
  }
}
