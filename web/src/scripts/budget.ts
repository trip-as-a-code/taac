// The budget in the viewer's display currency, for whoever the people lens
// selects. Lines carry fractions (who bears, who paid), so any selection and
// any currency can be computed here without the server.

import type { CostLine } from '@taac/core'

import { lineDebts, pairDebts, type Debt, type PairDebt } from '@/lib/debts'
import { add, plus, zero, type Sum } from '@/lib/sum'
import { inLens, type Lens } from '@/scripts/lens'
import { value } from '@/scripts/money'

export interface BudgetData {
  base: string
  lines: CostLine[]
  ideas: CostLine[]
  /** For each choice, how many of its ideas still count: the cheapest ones. */
  choices: Record<string, number>
}

export interface Computed {
  planned: Sum
  committed: Sum
  possible: Sum
  /** Set aside for buying on the spot: part of planned, never committed. */
  reserved: Sum
  /** Same, some of it converted at today's rate. */
  reservedEstimated: boolean
  /** Some amounts were converted at today's rate rather than charged. */
  estimated: boolean
  /** Same, among booked costs only. */
  committedEstimated: boolean
  /** Currencies some line had no rate from into the display currency: those parts stay in them. */
  unconverted: string[]
  byKind: Map<string, Sum>
  /** What moved in each currency (charged, else quoted), for the selection. */
  byCurrency: Map<string, number>
  members: Map<string, { paid: Sum; share: Sum }>
  /** Who owes whom, per pair, with the expenses behind each debt. */
  settlements: PairDebt[]
  /** Per line: the whole line and the selection's part, in display currency or its own without a rate. */
  lines: { total: Sum; mine: Sum; exact: boolean }[]
}

const priced = (l: CostLine) => ({ amount: l.amount, currency: l.currency, charged: l.charged })

/** The fraction of a line the lens owns: everyone's when nobody is selected. */
export function owned(fractions: Record<string, number>, lens: Lens): number {
  if (!lens.people.length) return 1
  return lens.people.reduce((sum, p) => sum + (fractions[p] ?? 0), 0)
}

export function computeBudget(data: BudgetData, lens: Lens, members: string[]): Computed {
  const result: Computed = {
    planned: zero(),
    committed: zero(),
    possible: zero(),
    reserved: zero(),
    reservedEstimated: false,
    estimated: false,
    committedEstimated: false,
    unconverted: [],
    byKind: new Map(),
    byCurrency: new Map(),
    members: new Map(members.map((m) => [m, { paid: zero(), share: zero() }])),
    settlements: [],
    lines: [],
  }
  const unconverted = new Set<string>()
  const debts: { index: number; currency?: string; debts: Debt[] }[] = []
  for (const line of data.lines) {
    const shown = value(priced(line))
    // Without a rate, the line counts as paid, in its own currency.
    const currency = shown ? undefined : line.settledCurrency
    const amount = shown ? shown.amount : line.settledAmount
    if (currency) unconverted.add(currency)
    const part = (f: number) => add(zero(), amount * f, currency)
    for (const [m, f] of Object.entries(line.shares)) add(result.members.get(m)!.share, amount * f, currency)
    for (const [m, f] of Object.entries(line.paid)) add(result.members.get(m)!.paid, amount * f, currency)
    const visible = inLens(Object.keys(line.shares), lens)
    const mine = part(visible ? owned(line.shares, lens) : 0)
    const exact = shown?.exact ?? true
    result.lines.push({ total: part(1), mine, exact })
    if (!line.settled)
      debts.push({
        index: result.lines.length - 1,
        currency,
        debts: lineDebts(line.shares, line.paid, amount, line.owedBy),
      })
    if (!visible) continue
    result.estimated ||= !exact
    result.planned = plus(result.planned, mine)
    if (line.kind === 'spending') {
      result.reserved = plus(result.reserved, mine)
      result.reservedEstimated ||= !exact
    }
    if (line.committed) {
      result.committed = plus(result.committed, mine)
      result.committedEstimated ||= !exact
    }
    result.byKind.set(line.kind, plus(result.byKind.get(line.kind) ?? zero(), mine))
    const moved = line.settledAmount * owned(line.shares, lens)
    result.byCurrency.set(line.settledCurrency, (result.byCurrency.get(line.settledCurrency) ?? 0) + moved)
  }
  // Possible spend: each idea in full, but of a choice's alternatives only
  // the cheapest it still picks (none once plans settled it).
  const perIdea = new Map<string, { choice?: string; amount: Sum }>()
  for (const idea of data.ideas) {
    if (!inLens(Object.keys(idea.shares), lens)) continue
    const shown = value(priced(idea))
    const currency = shown ? undefined : idea.settledCurrency
    if (currency) unconverted.add(currency)
    const entry = perIdea.get(idea.item) ?? { choice: idea.choice, amount: zero() }
    add(entry.amount, (shown ? shown.amount : idea.settledAmount) * owned(idea.shares, lens), currency)
    perIdea.set(idea.item, entry)
  }
  const byChoice = new Map<string, Sum[]>()
  for (const { choice, amount } of perIdea.values()) {
    if (choice) byChoice.set(choice, [...(byChoice.get(choice) ?? []), amount])
    else result.possible = plus(result.possible, amount)
  }
  // Cheapest by what converted; ones without a rate can't be compared and go last.
  for (const [choice, amounts] of byChoice)
    for (const amount of amounts
      .toSorted((a, b) => hasRest(a) - hasRest(b) || a.amount - b.amount)
      .slice(0, data.choices[choice] ?? 1))
      result.possible = plus(result.possible, amount)
  result.settlements = pairDebts(debts)
  result.unconverted = [...unconverted].sort()
  return result
}

const hasRest = (sum: Sum) => Number(Object.keys(sum.rest).length > 0)
