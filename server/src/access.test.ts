import { describe, expect, it } from 'vitest'

import {
  calendarSlug,
  decide,
  decideVault,
  isPublicPath,
  localizedText,
  normalise,
  sanitizeNext,
  serverSecretsFor,
  splitLocale,
  tripOf,
  visibleTrips,
} from './access'

const manifest = normalise({
  title: 'Trips',
  auth: 'github',
  trips: {
    japan: { title: 'Japan', public: false, logins: ['Alex', 'robin'] },
    lisbon: { title: 'Lisbon', public: true, logins: [] },
  },
  slugs: ['japan', 'lisbon'],
  locales: ['en', 'ru'],
  defaultLocale: 'en',
})

describe('who sees what', () => {
  it('asks the signed-out to sign in, except on public paths and public trips', () => {
    expect(decide('/', null, manifest)).toBe('sign-in')
    expect(decide('/_astro/app.js', null, manifest)).toBe('sign-in')
    expect(decide('/ru/trips/japan/map/', null, manifest)).toBe('sign-in')
    expect(decide('/trips/lisbon/', null, manifest)).toBe('open')
    for (const path of [
      '/login',
      '/ru/login',
      '/api/auth/github',
      '/api/auth/callback',
      '/api/me',
      '/healthz',
      '/icons/192.png',
    ])
      expect(isPublicPath(path, manifest)).toBe(true)
  })

  it('lets a trip’s people in, case-insensitively, and nobody else', () => {
    expect(decide('/trips/japan/', 'alex', manifest)).toBe('open')
    expect(decide('/trips/japan/', 'stranger', manifest)).toBe('forbidden')
    // The site itself is for whoever is on some trip.
    expect(decide('/', 'robin', manifest)).toBe('open')
    expect(decide('/', 'stranger', manifest)).toBe('forbidden')
    expect(visibleTrips('robin', manifest)).toEqual(['japan', 'lisbon'])
    expect(visibleTrips('stranger', manifest)).toEqual(['lisbon'])
  })

  it('opens everything on a public site', () => {
    const open = normalise({ trips: { japan: { logins: ['a'] } }, slugs: ['japan'] })
    expect(open.auth).toBeNull()
    expect(decide('/trips/japan/', null, open)).toBe('open')
  })

  it('splits locales and finds trips', () => {
    expect(splitLocale('/ru', manifest)).toEqual({ locale: 'ru', rest: '/' })
    expect(splitLocale('/run/', manifest)).toEqual({ locale: null, rest: '/run/' })
    expect(tripOf('/ru/trips/japan/budget/', manifest)).toBe('japan')
    expect(calendarSlug('/trips/japan/calendar.ics')).toBe('japan')
    expect(calendarSlug('/trips/japan/calendar-robin.ics')).toBe('japan')
    expect(calendarSlug('/trips/japan/calendar-../x.ics')).toBeNull()
    expect(calendarSlug('/ru/trips/japan/calendar.ics')).toBeNull()
  })
})

describe('sanitizeNext', () => {
  it('keeps same-origin paths only', () => {
    expect(sanitizeNext('/trips/japan/?day=2', '/')).toBe('/trips/japan/?day=2')
    for (const bad of ['//evil.example', 'https://evil.example', '/\\evil.example', 'trips', '', null, '/a\nb']) {
      expect(sanitizeNext(bad, '/ru/')).toBe('/ru/')
    }
  })
})

describe('manifest', () => {
  it('normalises a missing or partial manifest to everything open', () => {
    const empty = normalise(undefined)
    expect(empty.auth).toBeNull()
    expect(empty.trips).toEqual({})
  })

  it('accepts per-language titles and falls back to English', () => {
    const titled = normalise({ title: { en: 'Trips', ru: 'Поездки' } })
    expect(localizedText(titled.title, 'ru')).toBe('Поездки')
    expect(localizedText(titled.title, 'de')).toBe('Trips')
    expect(localizedText(normalise({ title: 'Plain' }).title, 'ru')).toBe('Plain')
  })

  it('hands each secret source to the people it serves', () => {
    const manifest = normalise({
      auth: 'github',
      secrets: [
        { id: 'duo', kdbx: true, trips: [], ownerLogins: ['Sam', 'Robin'], viewers: false },
        { id: 'lisbon', kdbx: true, trips: ['lisbon'], ownerLogins: [], viewers: false },
        { id: 'server', server: { dir: '/run/secrets/taac' }, trips: [], ownerLogins: [], viewers: true },
      ],
      trips: {
        lisbon: {
          title: 'Lisbon',
          logins: ['alex', 'robin', 'sam'],
          roles: { alex: 'member', robin: 'viewer', sam: 'member' },
          secrets: { FLIGHT: ['alex', 'robin'], HOTEL: ['sam'] },
        },
        tokyo: { title: 'Tokyo', logins: ['robin'], roles: { robin: 'member' }, secrets: {} },
      },
      slugs: ['lisbon', 'tokyo'],
      locales: ['en'],
      defaultLocale: 'en',
    })

    // Owners only, on any trip they're members of; robin only views Lisbon but is a member of Tokyo.
    expect(decideVault('/secrets/duo.kdbx', 'sam', manifest)).toBe('open')
    expect(decideVault('/secrets/duo.kdbx', 'robin', manifest)).toBe('open')
    expect(decideVault('/secrets/duo.kdbx', 'alex', manifest)).toBe('forbidden')
    expect(decideVault('/secrets/duo.kdbx', null, manifest)).toBe('sign-in')
    // A trip's vault: its members, not its viewers.
    expect(decideVault('/secrets/lisbon.kdbx', 'alex', manifest)).toBe('open')
    expect(decideVault('/secrets/lisbon.kdbx', 'robin', manifest)).toBe('forbidden')
    // Server values aren't a file, and unknown ones don't exist.
    expect(decideVault('/secrets/server.kdbx', 'alex', manifest)).toBe('forbidden')
    expect(decideVault('/secrets/nope.kdbx', 'alex', manifest)).toBe('forbidden')
    expect(decideVault('/trips/lisbon/', 'alex', manifest)).toBeNull()

    // The server's values: what belongs to your plans, viewers included here.
    const names = (login: string | null) =>
      serverSecretsFor('lisbon', login, manifest).map(({ source, names }) => [source.id, names])
    expect(names('alex')).toEqual([['server', ['FLIGHT']]])
    expect(names('robin')).toEqual([['server', ['FLIGHT']]])
    expect(names('sam')).toEqual([['server', ['HOTEL']]])
    expect(names(null)).toEqual([])
    expect(names('stranger')).toEqual([])
  })
})
