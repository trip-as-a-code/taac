// Who owes whom, expense by expense. Each cost line says what fraction each
// member bears and paid; whoever paid less than their part owes the ones who
// paid more, in proportion. Summed per pair and netted, that is a settlement
// you can trace back to the expenses behind it. An expense without a rate into
// the display currency stays in its own currency, so a settlement can be a
// sum of several.

import { add, CENT, isZero, scale, sign, zero, type Sum } from '@/lib/sum'

export interface Debt {
  from: string
  to: string
  amount: number
}

/**
 * Debts one expense of `amount` creates. Settled lines (paid = shares) create
 * none. With `owedBy`, everyone else's debt is that member's.
 */
export function lineDebts(
  shares: Record<string, number>,
  paid: Record<string, number>,
  amount: number,
  owedBy?: string,
): Debt[] {
  const members = [...new Set([...Object.keys(shares), ...Object.keys(paid), ...(owedBy ? [owedBy] : [])])]
  let net = members.map((m) => [m, ((paid[m] ?? 0) - (shares[m] ?? 0)) * amount] as const)
  if (owedBy) {
    const owed = net.filter(([m, v]) => m !== owedBy && v < 0).reduce((sum, [, v]) => sum + v, 0)
    net = net.map(([m, v]) => [m, m === owedBy ? v + owed : v < 0 ? 0 : v] as const)
  }
  const owed = net.filter(([, v]) => v > CENT)
  const owing = net.filter(([, v]) => v < -CENT)
  const total = owed.reduce((sum, [, v]) => sum + v, 0)
  return owing.flatMap(([from, v]) => owed.map(([to, w]) => ({ from, to, amount: (-v * w) / total })))
}

export interface PairDebt {
  from: string
  to: string
  amount: Sum
  /** What each expense adds to this debt, in its currency when it had no rate; negative ones offset it. */
  lines: { index: number; amount: number; currency?: string }[]
}

/**
 * Every expense's debts, summed and netted per pair of people. A line's
 * `currency` says its debts are in that currency, for want of a rate into the
 * display one.
 */
export function pairDebts(lines: { index: number; currency?: string; debts: Debt[] }[]): PairDebt[] {
  const pairs = new Map<
    string,
    { a: string; b: string; net: Sum; lines: Map<number, { amount: number; currency?: string }> }
  >()
  for (const { index, currency, debts } of lines) {
    for (const d of debts) {
      const [a, b] = d.from < d.to ? [d.from, d.to] : [d.to, d.from]
      const signed = d.from === a ? d.amount : -d.amount
      const key = `${a}\u0000${b}`
      const pair = pairs.get(key) ?? { a, b, net: zero(), lines: new Map() }
      add(pair.net, signed, currency)
      const line = pair.lines.get(index) ?? { amount: 0, currency }
      line.amount += signed
      pair.lines.set(index, line)
      pairs.set(key, pair)
    }
  }
  return [...pairs.values()]
    .filter((p) => !isZero(p.net))
    .map((p) => {
      const forward = sign(p.net) > 0
      return {
        from: forward ? p.a : p.b,
        to: forward ? p.b : p.a,
        amount: forward ? p.net : scale(p.net, -1),
        lines: [...p.lines]
          .map(([index, l]) => ({ index, ...l, amount: forward ? l.amount : -l.amount }))
          .filter((l) => Math.abs(l.amount) > CENT)
          // Converted ones by size, then the ones without a rate.
          .sort((x, y) => Number(x.currency !== undefined) - Number(y.currency !== undefined) || y.amount - x.amount),
      }
    })
    .sort((x, y) => y.amount.amount - x.amount.amount)
}
