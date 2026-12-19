// Money added up across currencies: what converted into the display
// currency, and what had no rate into it, kept apart in its own currency
// rather than dropped.

/** Anything smaller is nothing: rounding left over from splitting. */
export const CENT = 0.005

export interface Sum {
  /** In the display currency. */
  amount: number
  /** Without a rate into it, by currency. */
  rest: Record<string, number>
}

export const zero = (): Sum => ({ amount: 0, rest: {} })

/** Adds `amount` to `sum`: in the display currency, or in `currency` when it had no rate. */
export function add(sum: Sum, amount: number, currency?: string): Sum {
  if (currency === undefined) sum.amount += amount
  else sum.rest[currency] = (sum.rest[currency] ?? 0) + amount
  return sum
}

export function plus(a: Sum, b: Sum): Sum {
  const sum = { amount: a.amount, rest: { ...a.rest } }
  add(sum, b.amount)
  for (const [currency, amount] of Object.entries(b.rest)) add(sum, amount, currency)
  return sum
}

export function scale(sum: Sum, by: number): Sum {
  return {
    amount: sum.amount * by,
    rest: Object.fromEntries(Object.entries(sum.rest).map(([c, v]) => [c, v * by])),
  }
}

/** The currencies with something left unconverted. */
export function unconverted(sum: Sum): string[] {
  return Object.keys(sum.rest).filter((c) => Math.abs(sum.rest[c]!) > CENT)
}

export const isZero = (sum: Sum): boolean => Math.abs(sum.amount) <= CENT && unconverted(sum).length === 0

/**
 * Which way it points: the display-currency part's sign, else the largest
 * unconverted part's. Without a rate there's no telling which outweighs.
 */
export function sign(sum: Sum): number {
  if (Math.abs(sum.amount) > CENT) return Math.sign(sum.amount)
  const largest = Object.values(sum.rest).reduce((a, b) => (Math.abs(b) > Math.abs(a) ? b : a), 0)
  return Math.abs(largest) > CENT ? Math.sign(largest) : 0
}
