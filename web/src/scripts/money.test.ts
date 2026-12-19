import { describe, expect, it } from 'vitest'

import { priceText, sumText } from './money'

const rates = { date: '2026-10-30', rates: { EUR: 1, JPY: 160, USD: 1.08 } }

describe('priceText', () => {
  it('converts what is not in the display currency, marked as an estimate', () => {
    expect(priceText({ amount: 16000, currency: 'JPY' }, 'EUR', rates, 'en')).toBe('≈ €100')
  })

  it('keeps a price already in the display currency exact', () => {
    expect(priceText({ amount: 45, currency: 'EUR' }, 'EUR', rates, 'en')).toBe('€45')
  })

  it('prefers what was actually charged', () => {
    const charged = { amount: 6.1, currency: 'EUR' }
    expect(priceText({ amount: 1000, currency: 'JPY', charged }, 'EUR', rates, 'en')).toBe('€6.10')
  })

  it('has nothing to say without a rate', () => {
    expect(priceText({ amount: 10, currency: 'GBP' }, 'EUR', rates, 'en')).toBeNull()
    expect(priceText({ amount: 10, currency: 'JPY' }, 'EUR', null, 'en')).toBeNull()
  })
})

describe('sumText', () => {
  it('reads a sum in one currency as a plain amount', () => {
    expect(sumText({ amount: 109.9, rest: {} }, 'EUR', 'en')).toBe('€109.90')
  })

  it('adds what had no rate after it, in its own currency', () => {
    expect(sumText({ amount: 109.9, rest: { JPY: -360 } }, 'EUR', 'en')).toBe('€109.90 − ¥360')
    expect(sumText({ amount: 2340.5, rest: { JPY: 12600, USD: 0.001 } }, 'EUR', 'en')).toBe('€2,340.50 + ¥12,600')
  })

  it('leaves out an empty display part', () => {
    expect(sumText({ amount: 0, rest: { JPY: 360 } }, 'EUR', 'en')).toBe('¥360')
  })
})
