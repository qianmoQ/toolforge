import { usePlugin } from '@toolforge/plugin-ui-sdk'
import type { Row } from './types'

/** 每期月供的本金与利息构成（堆叠面积图），只负责绘制后端算好的数据 */
export function Chart({ rows }: { rows: Row[] }) {
  const { t } = usePlugin()
  if (rows.length < 2) return null
  const width = 600
  const height = 140
  const max = Math.max(...rows.map((r) => r.payment)) || 1
  const x = (i: number) => (i / (rows.length - 1)) * width
  const y = (v: number) => height - (v / max) * (height - 8)
  const line = (values: number[]) => values.map((v, i) => `${i === 0 ? 'M' : 'L'}${x(i).toFixed(1)},${y(v).toFixed(1)}`).join('')
  const interest = rows.map((r) => r.interest)
  const total = rows.map((r) => r.payment)
  const area = (top: number[], bottom: number[]) => `${line(top)}L${x(rows.length - 1)},${y(bottom[bottom.length - 1])}${bottom.map((v, i) => [i, v] as const).reverse().map(([i, v]) => `L${x(i).toFixed(1)},${y(v).toFixed(1)}`).join('')}Z`
  const zeros = rows.map(() => 0)
  return (
    <figure className="space-y-1.5">
      <svg viewBox={`0 0 ${width} ${height}`} className="h-36 w-full" preserveAspectRatio="none" role="img" aria-label={t('chart.label')}>
        <path d={area(interest, zeros)} className="fill-warning/40" />
        <path d={area(total, interest)} className="fill-primary/40" />
        <path d={line(total)} className="fill-none stroke-primary" strokeWidth={1.5} vectorEffect="non-scaling-stroke" />
      </svg>
      <figcaption className="flex gap-4 text-xs text-fg-muted">
        <span className="flex items-center gap-1.5">
          <span className="size-2.5 rounded-sm bg-primary/60" />
          {t('chart.principal')}
        </span>
        <span className="flex items-center gap-1.5">
          <span className="size-2.5 rounded-sm bg-warning/60" />
          {t('chart.interest')}
        </span>
      </figcaption>
    </figure>
  )
}
