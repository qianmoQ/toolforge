export type Status = 'valid' | 'unconfirmed' | 'invalid'

export interface Issue {
  code: string
  params: Record<string, unknown>
}

export interface DivisionName {
  name: string
  start: number | null
  end: number | null
}

export interface Report {
  input: string
  status: Status
  normalized: string | null
  length: number
  region: {
    code: string
    province: string | null
    city: string | null
    county: string | null
    known: boolean
    current: boolean
    history: DivisionName[]
  } | null
  birth: string | null
  age: number | null
  gender: 'male' | 'female' | null
  sequence: string | null
  centenarian: boolean
  check: { expected: string; actual: string; ok: boolean } | null
  issues: Issue[]
}

export interface Batch {
  reports: Report[]
  summary: { valid: number; unconfirmed: number; invalid: number; duplicates: number }
}

/** 本地日期（YYYY-MM-DD），用于计算年龄 */
export function localToday() {
  const now = new Date()
  const pad = (n: number) => String(n).padStart(2, '0')
  return `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`
}
