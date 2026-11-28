/**
 * The access manifest the web build emits at /_taac/access.json, and the
 * rules derived from it: which paths are open to everyone, which need a
 * signed-in GitHub account, and which trip that account must be on.
 */

import { readFile } from 'node:fs/promises'
import { join } from 'node:path'

/** One string for every language, or one per language. */
export type Text = string | Record<string, string>

/** How the server reads a source's values: exactly one of these. */
export interface SecretProvider {
  file?: string
  dir?: string
  env?: string
  exec?: string[]
}

/** One of the site's secret sources, as the server sees it. */
export interface SecretSourceAccess {
  id: string
  /** A KeePass file the site serves to the people it's for. */
  kdbx: boolean
  /** Values the server reads and shows to the people they're for. */
  server?: SecretProvider
  /** Slugs it serves; empty for every trip. */
  trips: string[]
  /** Only these usernames; empty for every member. */
  ownerLogins: string[]
  viewers: boolean
}

export interface TripAccess {
  title: string
  /** Open to everyone, signed in or not. */
  public: boolean
  /** Lowercase GitHub usernames who may see it: its members'. */
  logins: string[]
  /** Each of those usernames' role: what they may do beyond looking. */
  roles: Record<string, Role>
  /** Each secret the trip names, with the usernames of the people it belongs to. */
  secrets: Record<string, string[]>
}

/** `member`: everything; `viewer`: looks and comments. */
export type Role = 'member' | 'viewer'

export interface AccessManifest {
  title: Text
  /** `github`: signing in is required for everything not public. */
  auth: 'github' | null
  /** Where secrets come from, first match winning. */
  secrets: SecretSourceAccess[]
  trips: Record<string, TripAccess>
  /** Every trip on the site. */
  slugs: string[]
  locales: string[]
  defaultLocale: string
}

export const EMPTY_MANIFEST: AccessManifest = {
  title: 'taac',
  auth: null,
  secrets: [],
  trips: {},
  slugs: [],
  locales: ['en'],
  defaultLocale: 'en',
}

export const MANIFEST_PATH = '_taac/access.json'

/** Reads the manifest from the built site; a missing one means everything is open. */
export async function loadManifest(dist: string): Promise<AccessManifest> {
  try {
    return normalise(JSON.parse(await readFile(join(dist, MANIFEST_PATH), 'utf8')))
  } catch {
    return EMPTY_MANIFEST
  }
}

export function normalise(raw: unknown): AccessManifest {
  const value = (raw ?? {}) as Partial<AccessManifest>
  const locales = Array.isArray(value.locales) && value.locales.length ? value.locales : EMPTY_MANIFEST.locales
  const trips: Record<string, TripAccess> = {}
  for (const [slug, trip] of Object.entries(value.trips && typeof value.trips === 'object' ? value.trips : {})) {
    trips[slug] = {
      title: typeof trip?.title === 'string' ? trip.title : slug,
      public: trip?.public === true,
      logins: usernames(trip?.logins),
      roles: roles(trip?.roles),
      secrets: secretUses(trip?.secrets),
    }
  }
  return {
    title: isText(value.title) ? value.title : EMPTY_MANIFEST.title,
    auth: value.auth === 'github' ? 'github' : null,
    secrets: Array.isArray(value.secrets) ? value.secrets.flatMap(secretSource) : [],
    trips,
    slugs: Array.isArray(value.slugs) ? value.slugs.filter((s): s is string => typeof s === 'string') : [],
    locales,
    defaultLocale: typeof value.defaultLocale === 'string' ? value.defaultLocale : (locales[0] ?? 'en'),
  }
}

function secretUses(value: unknown): Record<string, string[]> {
  const out: Record<string, string[]> = {}
  if (value && typeof value === 'object')
    for (const [name, logins] of Object.entries(value)) out[name] = usernames(logins)
  return out
}

function secretSource(value: unknown): SecretSourceAccess[] {
  const s = (value ?? {}) as Partial<SecretSourceAccess>
  if (typeof s.id !== 'string') return []
  const server = s.server && typeof s.server === 'object' ? s.server : undefined
  return [
    {
      id: s.id,
      kdbx: s.kdbx === true,
      ...(server ? { server } : {}),
      trips: Array.isArray(s.trips) ? s.trips.filter((t): t is string => typeof t === 'string') : [],
      ownerLogins: usernames(s.ownerLogins),
      viewers: s.viewers === true,
    },
  ]
}

function roles(value: unknown): Record<string, Role> {
  const out: Record<string, Role> = {}
  if (value && typeof value === 'object')
    for (const [login, role] of Object.entries(value))
      if (role === 'member' || role === 'viewer') out[login.toLowerCase()] = role
  return out
}

function usernames(value: unknown): string[] {
  return Array.isArray(value) ? value.filter((l): l is string => typeof l === 'string').map((l) => l.toLowerCase()) : []
}

function isText(value: unknown): value is Text {
  return (
    typeof value === 'string' ||
    (typeof value === 'object' && value !== null && Object.values(value).every((v) => typeof v === 'string'))
  )
}

/** Exact language, then English, then whatever there is. */
export function localizedText(text: Text, lang: string): string {
  if (typeof text === 'string') return text
  return text[lang] ?? text.en ?? Object.values(text)[0] ?? ''
}

export function isProtected(manifest: AccessManifest): boolean {
  return manifest.auth !== null
}

export function extraLocales(manifest: AccessManifest): string[] {
  return manifest.locales.filter((locale) => locale !== manifest.defaultLocale)
}

/** Splits a non-default locale prefix (`/ru/...`) off a path. */
export function splitLocale(path: string, manifest: AccessManifest): { locale: string | null; rest: string } {
  for (const locale of extraLocales(manifest)) {
    if (path === `/${locale}`) return { locale, rest: '/' }
    if (path.startsWith(`/${locale}/`)) return { locale, rest: path.slice(locale.length + 1) }
  }
  return { locale: null, rest: path }
}

const PUBLIC_EXACT = new Set([
  '/login',
  '/api/auth/github',
  '/api/auth/callback',
  '/api/logout',
  '/api/me',
  '/healthz',
  '/favicon.svg',
  '/robots.txt',
  '/manifest.webmanifest',
])

export function isPublicPath(path: string, manifest: AccessManifest): boolean {
  if (PUBLIC_EXACT.has(path) || path.startsWith('/icons/')) return true
  const { locale, rest } = splitLocale(path, manifest)
  return locale !== null && rest === '/login'
}

/** The trip slug a path belongs to (`/trips/<slug>/…`, locale-prefixed or not). */
export function tripOf(path: string, manifest: AccessManifest): string | null {
  const { rest } = splitLocale(path, manifest)
  const match = /^\/trips\/([^/]+)(?:\/|$)/.exec(rest)
  return match?.[1] ? decodeURIComponent(match[1]) : null
}

/** Every GitHub username on any trip of the site: who may sign in at all. */
export function siteLogins(manifest: AccessManifest): Set<string> {
  return new Set(Object.values(manifest.trips).flatMap((t) => t.logins))
}

export type Decision = 'open' | 'sign-in' | 'forbidden'

/**
 * What a request to `path` needs from `login` (lowercase, or null when not
 * signed in): nothing, to sign in first, or it isn't theirs to see.
 */
export function decide(path: string, login: string | null, manifest: AccessManifest): Decision {
  if (manifest.auth === null || isPublicPath(path, manifest)) return 'open'
  const slug = tripOf(path, manifest)
  const trip = slug ? manifest.trips[slug] : undefined
  if (trip?.public) return 'open'
  if (!login) return 'sign-in'
  if (trip) return trip.logins.includes(login) ? 'open' : 'forbidden'
  return siteLogins(manifest).has(login) ? 'open' : 'forbidden'
}

/** The trips `login` may see, for the page to show only those. */
export function visibleTrips(login: string | null, manifest: AccessManifest): string[] {
  return manifest.slugs.filter((slug) => decide(`/trips/${slug}/`, login, manifest) === 'open')
}

/** A signed-in person's role on a trip, or null when they aren't one of its members. */
export function roleOf(slug: string, login: string | null, manifest: AccessManifest): Role | null {
  return login === null ? null : (manifest.trips[slug]?.roles[login] ?? null)
}

/** Who may tick a trip's packing list: its `member`s on a github site, anyone on a public one. */
export function mayTick(slug: string, login: string | null, manifest: AccessManifest): boolean {
  return !isProtected(manifest) || roleOf(slug, login, manifest) === 'member'
}

/** Same-origin absolute paths only; anything else falls back. */
export function sanitizeNext(next: string | null | undefined, fallback: string): string {
  if (!next || !next.startsWith('/') || next.startsWith('//') || next.includes('\\')) return fallback
  // Control characters (header splitting, tab/newline tricks).
  if ([...next].some((char) => char.charCodeAt(0) < 0x20)) return fallback
  return next
}

export function loginPath(locale: string | null, manifest: AccessManifest): string {
  return locale && locale !== manifest.defaultLocale ? `/${locale}/login` : '/login'
}

export function localeRoot(locale: string | null, manifest: AccessManifest): string {
  return locale && locale !== manifest.defaultLocale ? `/${locale}/` : '/'
}

/** `/trips/<slug>/calendar.ics` and per-person `calendar-<member>.ics`: the paths a calendar key unlocks. */
export function calendarSlug(path: string): string | null {
  const match = /^\/trips\/([^/]+)\/calendar(?:-[^/]+)?\.ics$/.exec(path)
  return match?.[1] ? decodeURIComponent(match[1]) : null
}

/**
 * Whether `login` gets what `source` keeps for trip `slug`: the source serves
 * the trip, `login` is one of its members (a viewer only when the source says
 * so), and one of its owners when it has any.
 */
export function mayRead(source: SecretSourceAccess, slug: string, login: string | null, manifest: AccessManifest) {
  if (source.trips.length > 0 && !source.trips.includes(slug)) return false
  const role = roleOf(slug, login, manifest)
  if (!role || (role === 'viewer' && !source.viewers)) return false
  return source.ownerLogins.length === 0 || source.ownerLogins.includes(login!)
}

/**
 * `/secrets/<id>.kdbx`: a KeePass file, encrypted but still only for the
 * people it serves on some trip, and never through a link. `null` for any
 * other path.
 */
export function decideVault(path: string, login: string | null, manifest: AccessManifest): Decision | null {
  const match = /^\/secrets\/([^/]+)\.kdbx$/.exec(splitLocale(path, manifest).rest)
  if (!match?.[1]) return null
  const source = manifest.secrets.find((s) => s.kdbx && s.id === decodeURIComponent(match[1]!))
  if (!source) return 'forbidden'
  if (manifest.auth === null) return 'open'
  if (!login) return 'sign-in'
  return manifest.slugs.some((slug) => mayRead(source, slug, login, manifest)) ? 'open' : 'forbidden'
}

/**
 * The secrets of trip `slug` the server holds for `login`, by source in
 * order: the names that belong to a plan, reservation or idea of theirs.
 */
export function serverSecretsFor(
  slug: string,
  login: string | null,
  manifest: AccessManifest,
): { source: SecretSourceAccess; names: string[] }[] {
  const trip = manifest.trips[slug]
  if (!trip || !login) return []
  const names = Object.entries(trip.secrets)
    .filter(([, logins]) => logins.includes(login))
    .map(([name]) => name)
  return manifest.secrets
    .filter((s) => s.server && mayRead(s, slug, login, manifest))
    .map((source) => ({ source, names }))
}
