import { describe, expect, it } from 'vitest'

import { lineDebts, pairDebts } from './debts'

const third = 1 / 3

describe('debts', () => {
  it('splits what one person paid among the others', () => {
    const debts = lineDebts({ a: third, b: third, c: third }, { a: 1 }, 90)
    expect(debts.map((d) => [d.from, d.to, Math.round(d.amount)])).toEqual([
      ['b', 'a', 30],
      ['c', 'a', 30],
    ])
  })

  it('lets one person owe for everyone', () => {
    const debts = lineDebts({ b: 0.5, c: 0.5 }, { a: 1 }, 100, 'b')
    expect(debts.map((d) => [d.from, d.to, Math.round(d.amount)])).toEqual([['b', 'a', 100]])
  })

  it('owes nothing when everyone paid their part', () => {
    expect(lineDebts({ a: 0.5, b: 0.5 }, { a: 0.5, b: 0.5 }, 100)).toEqual([])
  })

  it('nets each pair and keeps the expenses behind it', () => {
    const pairs = pairDebts([
      { index: 0, debts: lineDebts({ a: 0.5, b: 0.5 }, { a: 1 }, 100) },
      { index: 1, debts: lineDebts({ a: 0.5, b: 0.5 }, { b: 1 }, 40) },
    ])
    expect(pairs).toHaveLength(1)
    expect(pairs[0]).toMatchObject({ from: 'b', to: 'a', amount: { amount: 30, rest: {} } })
    expect(pairs[0].lines).toEqual([
      { index: 0, amount: 50 },
      { index: 1, amount: -20 },
    ])
  })
  it('keeps an expense without a rate in its own currency, offsetting the rest', () => {
    const pairs = pairDebts([
      { index: 0, debts: lineDebts({ a: 0.5, b: 0.5 }, { a: 1 }, 220) },
      { index: 1, currency: 'JPY', debts: lineDebts({ b: 1 }, { a: 1 }, 360) },
      { index: 2, debts: lineDebts({ a: 1 }, { b: 1 }, 20) },
    ])
    expect(pairs).toHaveLength(1)
    expect(pairs[0]).toMatchObject({ from: 'b', to: 'a', amount: { amount: 90, rest: { JPY: 360 } } })
    expect(pairs[0].lines).toEqual([
      { index: 0, amount: 110 },
      { index: 2, amount: -20 },
      { index: 1, amount: 360, currency: 'JPY' },
    ])
  })

  it('points a debt made only of unconverted amounts by the largest of them', () => {
    const [pair] = pairDebts([{ index: 0, currency: 'JPY', debts: lineDebts({ a: 1 }, { b: 1 }, 360) }])
    expect(pair).toMatchObject({ from: 'a', to: 'b', amount: { amount: 0, rest: { JPY: 360 } } })
  })
})
