export type Kind = 'commercial' | 'fund'
export type Method = 'equalPayment' | 'equalPrincipal'
export type Strategy = 'shortenTerm' | 'reducePayment'
export type LoanType = 'commercial' | 'fund' | 'combo'

export interface Summary {
  months: number
  totalPayment: number
  totalInterest: number
  totalPrepaid: number
  firstPayment: number
  lastPayment: number
  maxPayment: number
}

export interface Row {
  n: number
  date: string | null
  payment: number
  principal: number
  interest: number
  prepaid: number
  balance: number
  parts: { kind: Kind; payment: number; principal: number; interest: number; balance: number }[]
}

export interface Plan {
  rows: Row[]
  summary: Summary
  other: Summary
}

export interface Scenario {
  summary: Summary
  interestSaved: number
  monthsSaved: number
  partMonthsSaved: number
  nextPayment: number | null
}

export interface PrepayComparison {
  baseline: Summary
  shortenTerm: Scenario
  reducePayment: Scenario
}

export interface RateChangeForm {
  kind: Kind
  month: number
  rate: number
}

export interface Form {
  type: LoanType
  /** 万元 */
  commercialAmount: number
  commercialRate: number
  fundAmount: number
  fundRate: number
  years: number
  method: Method
  start: string
  rateChanges: RateChangeForm[]
  prepayOn: boolean
  prepayKind: Kind
  prepayMonth: number
  /** 万元 */
  prepayAmount: number
  prepayStrategy: Strategy
}

const nextMonth = () => {
  const now = new Date()
  const next = new Date(now.getFullYear(), now.getMonth() + 1, 1)
  return `${next.getFullYear()}-${String(next.getMonth() + 1).padStart(2, '0')}`
}

export const DEFAULT_FORM: Form = {
  type: 'commercial',
  commercialAmount: 100,
  commercialRate: 3.05,
  fundAmount: 60,
  fundRate: 2.85,
  years: 30,
  method: 'equalPayment',
  start: nextMonth(),
  rateChanges: [],
  prepayOn: false,
  prepayKind: 'commercial',
  prepayMonth: 36,
  prepayAmount: 20,
  prepayStrategy: 'shortenTerm',
}

/** 表单 → 后端参数（金额换算为元） */
export function toArgs(form: Form) {
  const parts = []
  if (form.type !== 'fund') parts.push({ kind: 'commercial', amount: form.commercialAmount * 10_000, rate: form.commercialRate })
  if (form.type !== 'commercial') parts.push({ kind: 'fund', amount: form.fundAmount * 10_000, rate: form.fundRate })
  const kinds = parts.map((p) => p.kind)
  return {
    parts,
    months: form.years * 12,
    method: form.method,
    start: /^\d{4}-\d{2}$/.test(form.start) ? form.start : undefined,
    rateChanges: form.rateChanges.filter((c) => kinds.includes(c.kind)),
    prepayments:
      form.prepayOn && kinds.includes(form.prepayKind)
        ? [{ kind: form.prepayKind, month: form.prepayMonth, amount: form.prepayAmount * 10_000, strategy: form.prepayStrategy }]
        : [],
  }
}

export const money = (value: number) => value.toLocaleString(undefined, { minimumFractionDigits: 2, maximumFractionDigits: 2 })
