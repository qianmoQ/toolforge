import { cn } from '@toolforge/ui'
import { usePlugin } from '@toolforge/plugin-ui-sdk'

export type Part = { kind: 'equal'; text: string } | { kind: 'change'; id: number; removed: string; added: string }

export interface DiffOut {
  parts: Part[]
  changes: number
}

export interface ChangeReviewProps {
  diff: DiffOut
  rejected: number[]
  onToggle: (id: number) => void
}

/**
 * 逐处采纳：每处改动显示删去与新增的文字，点击在「采纳」与「保留原文」之间切换。
 * 采纳时原文划掉、新文字高亮；保留原文时相反。
 */
export function ChangeReview({ diff, rejected, onToggle }: ChangeReviewProps) {
  const { t } = usePlugin()
  return (
    <div className="h-full overflow-auto whitespace-pre-wrap break-words p-3 text-[13px] leading-relaxed text-fg" data-selectable>
      {diff.parts.map((part, index) => {
        if (part.kind === 'equal') return <span key={index}>{part.text}</span>
        const kept = rejected.includes(part.id)
        return (
          <button
            key={index}
            type="button"
            title={kept ? t('review.accept') : t('review.reject')}
            aria-pressed={!kept}
            onClick={() => onToggle(part.id)}
            className="inline cursor-pointer rounded-sm text-left outline-none focus-visible:ring-2 focus-visible:ring-primary"
          >
            {part.removed && (
              <span className={cn(kept ? 'bg-surface-2 underline decoration-dotted' : 'bg-danger-soft text-danger line-through')}>{part.removed}</span>
            )}
            {part.added && (
              <span className={cn(kept ? 'text-fg-subtle line-through' : 'bg-success-soft text-success')}>{part.added}</span>
            )}
          </button>
        )
      })}
    </div>
  )
}
