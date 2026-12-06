import js from '@eslint/js'
import astro from 'eslint-plugin-astro'
import globals from 'globals'
import tseslint from 'typescript-eslint'

import { gitIgnored } from './scripts/git-ignored.mjs'

export default tseslint.config(
  {
    ignores: ['**/dist', '**/.astro', '**/node_modules', '.trunk', 'packages/core/pkg', 'target', ...gitIgnored()],
  },
  js.configs.recommended,
  ...tseslint.configs.recommended,
  ...astro.configs.recommended,
  {
    files: ['**/*.{js,mjs,ts,mts}'],
    languageOptions: {
      globals: { ...globals.node, ...globals.browser },
      // Another checkout of this repository inside it (a worktree) would
      // otherwise leave typescript-eslint unsure which tsconfig root is ours.
      parserOptions: { tsconfigRootDir: import.meta.dirname },
    },
  },
)
