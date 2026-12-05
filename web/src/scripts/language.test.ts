import { describe, expect, it } from 'vitest'

import { accountLanguageTarget } from './language'

const page = (href: string, lang = 'en', anyLang = false) => ({ href, lang, anyLang })

describe('following the account language', () => {
  it('opens the page in the account language', () => {
    expect(accountLanguageTarget(page('https://example.org/trips/lisbon/'), 'ru', '/ru/trips/lisbon/')).toBe(
      'https://example.org/ru/trips/lisbon/',
    )
  })

  it('stays on a page in that language already, or without a link to it', () => {
    expect(accountLanguageTarget(page('https://example.org/ru/', 'ru'), 'ru', '/ru/')).toBeNull()
    expect(accountLanguageTarget(page('https://example.org/'), 'ru', undefined)).toBeNull()
  })

  it('stays on the not-found page, which shows every language', () => {
    expect(accountLanguageTarget(page('https://example.org/ru/nowhere', 'en', true), 'ru', '/ru/404')).toBeNull()
  })

  it('never reloads the address it is on', () => {
    expect(accountLanguageTarget(page('https://example.org/ru/404'), 'ru', '/ru/404')).toBeNull()
  })
})
