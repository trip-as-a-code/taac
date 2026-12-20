import { describe, expect, it } from 'vitest'

import { deviceOf, mapsAppHref, webMapHref } from './maps-app'

const geo: [number, number] = [35.71023, 139.81275]

describe('deviceOf', () => {
  it('tells Android, iPhone and iPad, Mac and the rest apart', () => {
    const mac = 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 Version/18.5 Safari'
    expect(deviceOf('Mozilla/5.0 (Linux; Android 15; Pixel 9) AppleWebKit/537.36 Chrome/131.0 Mobile')).toBe('android')
    expect(deviceOf('Mozilla/5.0 (iPhone; CPU iPhone OS 18_5 like Mac OS X) AppleWebKit/605.1.15 Mobile/15E148')).toBe(
      'ios',
    )
    expect(deviceOf(mac)).toBe('mac')
    // iPadOS asks for the desktop site as a Mac, with a touch screen.
    expect(deviceOf(mac, 5)).toBe('ios')
    expect(deviceOf('Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 Chrome/131.0 Safari/537.36')).toBe('other')
    expect(deviceOf('Mozilla/5.0 (Windows NT 10.0; Win64; x64) Gecko/20100101 Firefox/133.0')).toBe('other')
  })
})

describe('mapsAppHref', () => {
  it('opens the web map where no app takes the place', () => {
    expect(mapsAppHref('Tokyo Skytree', geo, 'other')).toBe(webMapHref(geo))
    expect(webMapHref(geo)).toBe('https://www.google.com/maps/search/?api=1&query=35.71023%2C139.81275')
  })

  it('hands iPhone and iPad the place for the navigation app chosen in Settings', () => {
    expect(mapsAppHref('Tokyo Skytree', geo, 'ios')).toBe('geo-navigation:///place?coordinate=35.71023,139.81275')
  })

  it('names the place for the built-in app on a Mac', () => {
    expect(mapsAppHref('Tokyo Skytree', geo, 'mac')).toBe(
      'https://maps.apple.com/?ll=35.71023,139.81275&q=Tokyo%20Skytree',
    )
  })

  it('hands Android a geo intent with the web map to fall back on', () => {
    const href = mapsAppHref('Honjo-Azumabashi Station (Toei Asakusa Line)', geo, 'android')
    expect(href).toBe(
      'intent:35.71023,139.81275?q=35.71023,139.81275(Honjo-Azumabashi%20Station%20%28Toei%20Asakusa%20Line%29)' +
        '#Intent;scheme=geo;action=android.intent.action.VIEW;' +
        `S.browser_fallback_url=${encodeURIComponent(webMapHref(geo))};end`,
    )
  })
})
