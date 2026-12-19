// Money on screen: the viewer's display currency (remembered on this device)
// and ECB rates, fetched through the server once per session. Booked costs
// carry what was actually charged; everything else is converted at today's
// rate and marked as an estimate. Until rates arrive, or without them, prices
// show as paid.

import type { Rates } from '@taac/core'

import { iconId } from '@/lib/icons'
import { CENT, unconverted, type Sum } from '@/lib/sum'

const EVENT = 'taac:money'
const CURRENCY_KEY = 'taac:currency'
const RATES_KEY = 'taac:rates'
const WHOLE = new Set(['JPY', 'KRW', 'VND', 'ISK', 'HUF', 'CLP', 'IDR'])

/** What the ECB publishes a daily rate for, besides the euro. */
export const ECB_CURRENCIES = [
  'AUD',
  'BRL',
  'CAD',
  'CHF',
  'CNY',
  'CZK',
  'DKK',
  'GBP',
  'HKD',
  'HUF',
  'IDR',
  'ILS',
  'INR',
  'ISK',
  'JPY',
  'KRW',
  'MXN',
  'MYR',
  'NOK',
  'NZD',
  'PHP',
  'PLN',
  'RON',
  'SEK',
  'SGD',
  'THB',
  'TRY',
  'USD',
  'ZAR',
]

let rates: Rates | null = null
let display = ''
/** The trip's own currencies, from the page. */
let wanted: string[] = []
let refreshing = false

export interface Priced {
  amount: number
  currency: string
  charged?: { amount: number; currency: string }
}

/** Reads the trip's currencies and default display currency from the page, then today's rates. */
export function initMoney(): void {
  const raw = document.getElementById('taac-currencies')?.textContent
  const root = document.querySelector<HTMLElement>('[data-currency-default]')
  wanted = raw ? (JSON.parse(raw) as string[]) : []
  display = read<string>(CURRENCY_KEY, localStorage) ?? root?.dataset.currencyDefault ?? 'EUR'
  rates ??= read<Rates>(RATES_KEY, sessionStorage) ?? null
  if (missing().length) void refresh()
}

/** The currencies on screen this session's rates don't cover. */
function missing(): string[] {
  return [...new Set([...wanted, display])].filter((c) => c !== 'EUR' && !rates?.rates[c])
}

export function displayCurrency(): string {
  return display
}

export function ratesDate(): string | undefined {
  return rates?.date
}

export function setDisplayCurrency(code: string): void {
  display = code
  write(CURRENCY_KEY, code, localStorage)
  document.dispatchEvent(new CustomEvent(EVENT))
  if (missing().length) void refresh()
}

export function onMoney(listener: () => void): () => void {
  document.addEventListener(EVENT, listener)
  return () => document.removeEventListener(EVENT, listener)
}

export function knownCurrencies(): string[] {
  return rates ? Object.keys(rates.rates).sort() : []
}

/** `amount` of `from` in `to`, or null without a rate. */
export function convert(amount: number, from: string, to: string = display): number | null {
  return convertWith(rates, amount, from, to)
}

function convertWith(using: Rates | null, amount: number, from: string, to: string): number | null {
  if (from === to) return amount
  const a = using?.rates[from]
  const b = using?.rates[to]
  return a && b ? (amount / a) * b : null
}

/**
 * A price in the display currency. Exact when it is already in that currency
 * (charged or quoted), converted otherwise.
 */
export function value(priced: Priced, to: string = display): { amount: number; exact: boolean } | null {
  return valueWith(rates, priced, to)
}

function valueWith(using: Rates | null, priced: Priced, to: string): { amount: number; exact: boolean } | null {
  if (priced.charged?.currency === to) return { amount: priced.charged.amount, exact: true }
  if (priced.currency === to && !priced.charged) return { amount: priced.amount, exact: true }
  const source = priced.charged ?? priced
  const amount = convertWith(using, source.amount, source.currency, to)
  return amount === null ? null : { amount, exact: false }
}

export function format(amount: number, currency: string = display, options: Intl.NumberFormatOptions = {}): string {
  return formatIn(document.documentElement.lang, amount, currency, options)
}

function formatIn(lang: string, amount: number, currency: string, options: Intl.NumberFormatOptions = {}): string {
  const whole = WHOLE.has(currency) || options.maximumFractionDigits === 0
  return new Intl.NumberFormat(lang, {
    style: 'currency',
    currency,
    maximumFractionDigits: whole ? 0 : 2,
    minimumFractionDigits: whole || amount % 1 === 0 ? 0 : 2,
  }).format(amount)
}

/** A sum as it reads: `€109.90 − ¥360`, the `to` part first. */
export function sumText(sum: Sum, to: string, lang: string, options: Intl.NumberFormatOptions = {}): string {
  const rest = unconverted(sum)
  const parts = Math.abs(sum.amount) > CENT || !rest.length ? [formatIn(lang, sum.amount, to, options)] : []
  for (const currency of rest) {
    const amount = sum.rest[currency]!
    const text = formatIn(lang, Math.abs(amount), currency, options)
    parts.push(parts.length ? `${amount < 0 ? '−' : '+'} ${text}` : amount < 0 ? `−${text}` : text)
  }
  return parts.join(' ')
}

/**
 * Puts a sum in `el`, after `prefix`. When part of it had no rate, a warning
 * sign follows, and `hint` (its `{currencies}` filled in) says which.
 */
export function showSum(
  el: Element,
  sum: Sum,
  { prefix = '', hint, ...options }: Intl.NumberFormatOptions & { prefix?: string; hint?: string } = {},
): void {
  const text = prefix + sumText(sum, display, document.documentElement.lang, options)
  const rest = unconverted(sum)
  el.textContent = text
  if (!rest.length) return el.removeAttribute('title')
  const sign = document.createElementNS('http://www.w3.org/2000/svg', 'svg')
  sign.setAttribute('class', 'icon unconverted')
  sign.setAttribute('width', '14')
  sign.setAttribute('height', '14')
  sign.setAttribute('aria-hidden', 'true')
  const use = document.createElementNS('http://www.w3.org/2000/svg', 'use')
  use.setAttribute('href', `#${iconId('warning')}`)
  sign.append(use)
  // Kept with the last amount: never alone on a line.
  const cut = text.lastIndexOf(' ') + 1
  const tail = document.createElement('span')
  tail.className = 'unconverted-tail'
  tail.append(text.slice(cut), '\u00a0', sign)
  el.replaceChildren(text.slice(0, cut), tail)
  if (hint) el.setAttribute('title', hint.replace('{currencies}', rest.join(', ')))
}

/**
 * How a price reads in `to` at `using` rates — `≈` when converted — or null
 * without a rate. Pure: the build pre-renders the very text this script
 * would show, so nothing changes on load.
 */
export function priceText(priced: Priced, to: string, using: Rates | null, lang: string): string | null {
  const shown = valueWith(using, priced, to)
  return shown && `${shown.exact ? '' : '≈ '}${formatIn(lang, shown.amount, to)}`
}

/**
 * Fills every `[data-money]` (attributes: amount, currency, optional
 * charged-amount / charged-currency) with its display-currency amount. The
 * server-rendered original stays when there is no rate.
 */
export function renderMoney(root: ParentNode = document): void {
  for (const el of root.querySelectorAll<HTMLElement>('[data-money]')) {
    const original = el.dataset.original ?? el.textContent ?? ''
    el.dataset.original = original
    const priced: Priced = {
      amount: Number(el.dataset.amount),
      currency: el.dataset.currency!,
      charged: el.dataset.chargedCurrency
        ? { amount: Number(el.dataset.chargedAmount), currency: el.dataset.chargedCurrency }
        : undefined,
    }
    const text = priceText(priced, display, rates, document.documentElement.lang)
    if (!text) {
      el.textContent = original
      el.removeAttribute('title')
      continue
    }
    el.textContent = text
    el.title = text.startsWith('≈') ? original : ''
  }
}

/** Today's ECB rates through the server, which keeps them for a few hours; none without it. */
async function refresh(): Promise<void> {
  if (refreshing) return
  refreshing = true
  try {
    const quotes = [...new Set([...Object.keys(rates?.rates ?? {}), ...missing()])].filter((c) => c !== 'EUR')
    const response = await fetch(`/api/fx?base=EUR&quotes=${quotes.slice(0, 16).join(',')}`)
    if (!response.ok) return
    const live = (await response.json()) as { date: string; rates: Record<string, number> }
    rates = { date: live.date, rates: { EUR: 1, ...live.rates } }
    write(RATES_KEY, rates, sessionStorage)
    document.dispatchEvent(new CustomEvent(EVENT))
  } catch {
    // No rates: prices stay as paid.
  } finally {
    refreshing = false
  }
}

function read<T>(key: string, storage: Storage): T | undefined {
  try {
    const raw = storage.getItem(key)
    return raw ? (JSON.parse(raw) as T) : undefined
  } catch {
    return undefined
  }
}

function write(key: string, value: unknown, storage: Storage): void {
  try {
    storage.setItem(key, JSON.stringify(value))
  } catch {
    // Remembering is a convenience.
  }
}
