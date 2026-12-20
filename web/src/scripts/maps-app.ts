// "Open in map app": a place handed to the device's own map app. Android
// opens a `geo:` link in the default app (or asks which); iPhone and iPad
// open a `geo-navigation:` link in the navigation app chosen in Settings; a
// Mac opens its map links in the built-in app; elsewhere, Google Maps on the
// web.

import { closeOnBackdrop } from '@/scripts/sheet'

export type Device = 'android' | 'ios' | 'mac' | 'other'

/** iPadOS asks for desktop sites as a Mac, but unlike one it has a touch screen. */
export function deviceOf(userAgent: string, touchPoints = 0): Device {
  if (/Android/i.test(userAgent)) return 'android'
  if (/iPhone|iPad|iPod/.test(userAgent)) return 'ios'
  if (/Macintosh/.test(userAgent)) return touchPoints > 1 ? 'ios' : 'mac'
  return 'other'
}

export function webMapHref([lat, lon]: [number, number]): string {
  return `https://www.google.com/maps/search/?api=1&query=${lat}%2C${lon}`
}

/**
 * The link that opens a place on `device`. On Android it's an intent for
 * `geo:`, so Chrome falls back to the web map itself when no app takes it.
 */
export function mapsAppHref(name: string, geo: [number, number], device: Device): string {
  const [lat, lon] = geo
  switch (device) {
    // maps.apple.com always opens Apple Maps, whatever navigation app is chosen.
    case 'ios':
      return `geo-navigation:///place?coordinate=${lat},${lon}`
    case 'mac':
      return `https://maps.apple.com/?ll=${lat},${lon}&q=${encodeURIComponent(name)}`
    case 'android': {
      // The label goes in brackets after the point, so its own are escaped.
      const label = encodeURIComponent(name).replace(/\(/g, '%28').replace(/\)/g, '%29')
      const fallback = encodeURIComponent(webMapHref(geo))
      return `intent:${lat},${lon}?q=${lat},${lon}(${label})#Intent;scheme=geo;action=android.intent.action.VIEW;S.browser_fallback_url=${fallback};end`
    }
    default:
      return webMapHref(geo)
  }
}

/** How long a map app gets to take over before the page says nothing did. */
const WAIT_MS = 2000

/**
 * Points every `a[data-maps-app]` under `root` at this device's map app. The
 * page renders them with the web map, which is what stays without scripts.
 */
export function setupMapsLinks(root: ParentNode = document) {
  const device = deviceOf(navigator.userAgent, navigator.maxTouchPoints)
  for (const link of root.querySelectorAll<HTMLAnchorElement>('a[data-maps-app]')) {
    const geo = link.dataset.geo?.split(',').map(Number) as [number, number] | undefined
    if (!geo || geo.length !== 2) continue
    link.href = mapsAppHref(link.dataset.name ?? '', geo, device)
    // An app opens in place of the page, not in a new tab.
    if (device !== 'other') link.removeAttribute('target')
  }
  if (listening) return
  listening = true
  document.addEventListener('click', (event) => {
    const link = (event.target as Element).closest<HTMLAnchorElement>('a[data-maps-app]')
    if (link && deviceOf(navigator.userAgent) === 'android') watch(link)
  })
}

let listening = false

/**
 * A browser that doesn't know intents does nothing with the link. Opening an
 * app takes the focus or hides the page, and Chrome's fallback leaves it; if
 * none of that happens in time, nothing opened.
 */
function watch(link: HTMLAnchorElement) {
  let left = false
  const leave = () => (left = true)
  const hidden = () => document.visibilityState === 'hidden' && leave()
  window.addEventListener('blur', leave)
  window.addEventListener('pagehide', leave)
  document.addEventListener('visibilitychange', hidden)
  setTimeout(() => {
    window.removeEventListener('blur', leave)
    window.removeEventListener('pagehide', leave)
    document.removeEventListener('visibilitychange', hidden)
    if (!left && document.visibilityState === 'visible') failed(link)
  }, WAIT_MS)
}

function failed(link: HTMLAnchorElement) {
  const dialog = document.querySelector<HTMLDialogElement>('[data-maps-failed]')
  const geo = link.dataset.geo?.split(',').map(Number) as [number, number] | undefined
  if (!dialog || !geo) return
  if (!dialog.dataset.ready) {
    dialog.dataset.ready = ''
    closeOnBackdrop(dialog)
    dialog.querySelector('[data-maps-close]')?.addEventListener('click', () => dialog.close())
    dialog.querySelector('[data-maps-web]')?.addEventListener('click', () => dialog.close())
    dialog.querySelector('[data-maps-copy]')?.addEventListener('click', (event) => {
      const button = event.currentTarget as HTMLButtonElement
      void navigator.clipboard?.writeText(button.dataset.value ?? '').then(() => {
        button.querySelector('[data-maps-copy-label]')!.textContent = button.dataset.copied ?? ''
      })
    })
  }
  dialog.querySelector<HTMLAnchorElement>('[data-maps-web]')!.href = webMapHref(geo)
  const copy = dialog.querySelector<HTMLButtonElement>('[data-maps-copy]')!
  copy.dataset.value = `${geo[0]}, ${geo[1]}`
  copy.querySelector('[data-maps-copy-label]')!.textContent = copy.dataset.label ?? ''
  dialog.showModal()
}
