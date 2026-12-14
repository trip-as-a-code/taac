// Offline and speed. A trip's pages only change when the site is deployed, so
// they're kept per build and answered from here at once, and a page asks for
// its trip's other tabs to be fetched ahead. Each kept page answered checks
// (at most once a minute) for a new build, and one clears them. Hashed assets
// are cache-first. API calls and other origins pass through, except a trip's
// secrets, kept for when there's no signal (signing out deletes both caches).
const CACHE = 'taac-v1'
const PAGES = 'taac-pages'
/** Where the pages' build is noted: a key only, never a request. */
const BUILD_KEY = '/_taac/build'
const CHECK_MS = 60_000
let checkedAt = 0

self.addEventListener('install', () => self.skipWaiting())

self.addEventListener('activate', (event) => {
  event.waitUntil(
    caches
      .keys()
      .then((keys) => Promise.all(keys.filter((k) => k !== CACHE && k !== PAGES).map((k) => caches.delete(k))))
      .then(() => self.clients.claim()),
  )
})

// Browser notifications from the server (Web Push): what others did in a
// discussion. A tap opens the page with that discussion, in a tab already
// open on the site if there is one.
self.addEventListener('push', (event) => {
  const message = event.data?.json() ?? {}
  event.waitUntil(
    self.registration.showNotification(message.title ?? 'taac', {
      body: message.body,
      tag: message.tag,
      data: { url: message.url ?? '/' },
      icon: '/icons/icon-192.png',
    }),
  )
})

self.addEventListener('notificationclick', (event) => {
  event.notification.close()
  const url = new URL(event.notification.data?.url ?? '/', location.origin).href
  event.waitUntil(
    self.clients.matchAll({ type: 'window', includeUncontrolled: true }).then((windows) => {
      const tab = windows.find((w) => new URL(w.url).origin === location.origin)
      return tab ? tab.focus().then(() => tab.navigate(url)) : self.clients.openWindow(url)
    }),
  )
})

self.addEventListener('fetch', (event) => {
  const request = event.request
  const url = new URL(request.url)
  if (request.method !== 'GET' || url.origin !== location.origin) return
  const secrets = /^\/api\/trips\/[^/]+\/secrets$/.test(url.pathname)
  if (
    (url.pathname.startsWith('/api/') && !secrets) ||
    url.pathname === '/build.json' ||
    url.pathname.startsWith('/login')
  )
    return

  if (url.pathname.startsWith('/_astro/')) {
    event.respondWith(
      caches.match(request).then(
        (cached) =>
          cached ??
          fetch(request).then((response) => {
            if (response.ok) caches.open(CACHE).then((cache) => cache.put(request, response.clone()))
            return response
          }),
      ),
    )
    return
  }

  if (isPage(url)) {
    event.respondWith(page(event, request, url))
    return
  }

  event.respondWith(
    fetch(request)
      .then((response) => {
        // Never cache a redirect to the login page as if it were the content.
        if (response.ok && !response.redirected)
          caches.open(CACHE).then((cache) => cache.put(request, response.clone()))
        return response
      })
      .catch(() => caches.match(request).then((cached) => cached ?? Response.error())),
  )
})

// A trip's other tabs, asked for by a page once it has loaded (scripts/page.ts).
self.addEventListener('message', (event) => {
  if (event.data?.type === 'precache' && Array.isArray(event.data.urls)) event.waitUntil(precache(event.data.urls))
})

/** A page is an address without a file extension: `/trips/x/`, `/ru/trips/x/map/`. */
const isPage = (url) => !/\.[a-z0-9]+$/i.test(url.pathname) && !url.pathname.startsWith('/_taac/')

/** One copy per page, whatever is in its query (the people lens, an open discussion). */
const pageKey = (url) => url.origin + url.pathname

/** The page itself, not a redirect (to the login page, say) or an error. */
const keepable = (response) =>
  response.ok && !response.redirected && (response.headers.get('Content-Type') ?? '').includes('text/html')

async function page(event, request, url) {
  const pages = await caches.open(PAGES)
  const cached = await pages.match(pageKey(url))
  if (cached) {
    event.waitUntil(checkBuild())
    return cached
  }
  try {
    const response = await fetch(request)
    if (keepable(response)) event.waitUntil(pages.put(pageKey(url), response.clone()))
    return response
  } catch {
    // Offline and never kept here: the copy an older version kept, if any.
    return (await caches.match(request)) ?? Response.error()
  }
}

/** Clears the pages when the site has a new build, or this browser lost access. */
async function checkBuild() {
  if (Date.now() - checkedAt < CHECK_MS) return
  checkedAt = Date.now()
  try {
    const response = await fetch('/build.json', { cache: 'no-store', credentials: 'same-origin' })
    if (response.status === 401 || response.status === 403) return void (await caches.delete(PAGES))
    if (!response.ok) return
    const { buildId } = await response.json()
    const known = await (await caches.open(PAGES)).match(BUILD_KEY).then((r) => r?.text())
    if (known === buildId) return
    await caches.delete(PAGES)
    await (await caches.open(PAGES)).put(BUILD_KEY, new Response(buildId))
    // Open pages offer to reload into the new build.
    if (known !== undefined)
      for (const client of await self.clients.matchAll({ type: 'window' })) client.postMessage({ type: 'build' })
  } catch {
    // Offline: the kept pages stand.
  }
}

async function precache(urls) {
  await checkBuild()
  const pages = await caches.open(PAGES)
  for (const href of urls) {
    const url = new URL(href, location.origin)
    if (url.origin !== location.origin || !isPage(url) || (await pages.match(pageKey(url)))) continue
    try {
      const response = await fetch(pageKey(url), { credentials: 'same-origin' })
      if (response.status === 401 || response.status === 403) return
      if (!keepable(response)) continue
      const html = await response.clone().text()
      await pages.put(pageKey(url), response)
      await precacheAssets(html)
    } catch {
      // Offline: the rest waits for the next page.
      return
    }
  }
}

/** The scripts and styles a kept page loads, so switching to it needs no network at all. */
async function precacheAssets(html) {
  const cache = await caches.open(CACHE)
  // All at once: one at a time, each would wait out the round trip to the server.
  await Promise.all(
    [...new Set(html.match(/\/_astro\/[^"'\s)]+/g) ?? [])].map(async (path) => {
      if (await cache.match(path)) return
      const response = await fetch(path).catch(() => null)
      if (response?.ok) await cache.put(path, response)
    }),
  )
}
