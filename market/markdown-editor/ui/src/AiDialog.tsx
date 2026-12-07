import { useEffect, useState } from 'react'
import { Button, Checkbox, Input, Modal, Progress, SegmentedControl, Select, Spinner, toast } from '@toolforge/ui'
import { host, useCopy, usePlugin } from '@toolforge/plugin-ui-sdk'
import { ArrowDownToLine, Copy, Download, RefreshCw, Replace, Square } from 'lucide-react'
import { AI_ACTIONS, AI_LANGUAGES, AI_WRITER_ID, prefersInsert, useAiGeneration, type AiAction, type AiAvailability, type AiSettings } from './ai'

/** 打开对话框时已经确定的内容：选区、动作与 AI 是否可用 */
export interface AiJob {
  id: number
  action: AiAction
  availability: AiAvailability
  from: number
  to: number
  text: string
}

interface DiffSegment {
  kind: 'equal' | 'delete' | 'insert'
  text: string
}

interface DiffOut {
  segments: DiffSegment[]
  deleted: number
  inserted: number
}

type ResultView = 'diff' | 'result'

export interface AiDialogProps {
  job: AiJob | null
  settings: AiSettings
  onClose: () => void
  /** 写回编辑器；原文已被改动时返回 false */
  onApply: (job: AiJob, text: string, mode: 'replace' | 'insert') => boolean
}

/** 正文固定高度：生成中、对比、出错与引导下载模型几种状态切换时对话框不跳动 */
const BODY = 'h-80'

export function AiDialog({ job, settings, onClose, onApply }: AiDialogProps) {
  const { t, call, errorMessage } = usePlugin()
  const { copy } = useCopy()
  const generation = useAiGeneration()
  const [diff, setDiff] = useState<{ id: number; out: DiffOut } | null>(null)
  const [view, setView] = useState<ResultView>('diff')
  const ready = job?.availability === 'ready'
  const { start } = generation

  const run = () => {
    if (!job || !ready) return
    setDiff(null)
    void start({ action: job.action, text: job.text, language: settings.language, instruction: settings.instruction })
  }

  // 每个新任务打开时开始生成
  useEffect(() => {
    if (!job || job.availability !== 'ready') return
    void start({ action: job.action, text: job.text, language: settings.language, instruction: settings.instruction })
    // 设置在生成过程中改变不重新生成
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [job?.id, start])

  const output = generation.result?.text ?? null
  // 结果出来后在 Rust 中计算与原文的差异
  useEffect(() => {
    if (!job || output === null) return
    let alive = true
    call<DiffOut>('diff', { before: job.text, after: output })
      .then((out) => alive && setDiff({ id: job.id, out }))
      .catch((error) => alive && toast.error(errorMessage(error)))
    return () => {
      alive = false
    }
  }, [job, output, call, errorMessage])

  const currentDiff = diff && job && diff.id === job.id ? diff.out : null
  const noModel = job?.availability === 'missing' || generation.error?.code === 'ai.no_model'
  const close = () => {
    generation.cancel()
    onClose()
  }

  const apply = (mode: 'replace' | 'insert') => {
    if (!job || output === null) return
    if (onApply(job, output, mode)) close()
    else toast.error(t('ai.changed'))
  }

  const openWriter = () => {
    if (!host.openTool(AI_WRITER_ID)) toast.error(t('ai.unavailable'))
    close()
  }

  const progress = generation.progress && generation.progress.total > 0 ? (generation.progress.done / generation.progress.total) * 100 : null
  const insertFirst = job ? prefersInsert(job.action) : false

  const footer = !job ? null : job.availability === 'unavailable' ? (
    <Button onClick={close}>{t('ai.close')}</Button>
  ) : noModel ? (
    <>
      <Button onClick={close}>{t('ai.close')}</Button>
      <Button variant="primary" onClick={openWriter}>
        <Download />
        {t('ai.openWriter')}
      </Button>
    </>
  ) : generation.running ? (
    <Button onClick={generation.cancel}>
      <Square />
      {t('ai.stop')}
    </Button>
  ) : (
    <>
      <Button onClick={run}>
        <RefreshCw />
        {t('ai.retry')}
      </Button>
      {output !== null && (
        <>
          <Button onClick={() => void copy(output)}>
            <Copy />
            {t('ai.copy')}
          </Button>
          <Button variant={insertFirst ? 'primary' : 'outline'} onClick={() => apply('insert')}>
            <ArrowDownToLine />
            {t('ai.insert')}
          </Button>
          <Button variant={insertFirst ? 'outline' : 'primary'} onClick={() => apply('replace')}>
            <Replace />
            {t('ai.replace')}
          </Button>
        </>
      )}
    </>
  )

  let body
  if (!job) body = null
  else if (job.availability === 'unavailable') body = <Notice text={t('ai.unavailable')} />
  else if (noModel) body = <Notice text={t('ai.noModel')} />
  else if (generation.running || generation.status === 'idle')
    body = (
      <div className="flex h-full flex-col gap-2">
        <div className="flex items-center gap-2 text-xs text-fg-muted">
          <Spinner className="size-3.5" />
          {t(`ai.stages.${generation.stage ?? 'ai.load'}`)}
        </div>
        <Progress value={generation.stage === 'ai.write' || generation.stage === 'ai.read' ? progress : null} />
        <pre className="min-h-0 flex-1 overflow-auto whitespace-pre-wrap break-words rounded-control bg-surface-2 p-3 font-sans text-[13px] leading-relaxed text-fg" data-selectable>
          {generation.partial}
        </pre>
      </div>
    )
  else if (generation.status === 'failed' || generation.status === 'cancelled')
    body = <Notice text={generation.status === 'cancelled' ? t('ai.cancelled') : errorMessage(generation.error)} danger={generation.status === 'failed'} />
  else
    body = (
      <div className="flex h-full flex-col gap-2">
        <div className="flex items-center gap-2">
          <SegmentedControl
            size="sm"
            value={view}
            onValueChange={setView}
            options={[
              { value: 'diff', label: t('ai.viewDiff') },
              { value: 'result', label: t('ai.viewResult') },
            ]}
            aria-label={t('ai.view')}
          />
          {currentDiff && <span className="text-xs text-fg-subtle">{t('ai.changes', { deleted: currentDiff.deleted, inserted: currentDiff.inserted })}</span>}
          {generation.result?.truncated && <span className="text-xs text-warning">{t('ai.truncated')}</span>}
        </div>
        <div className="min-h-0 flex-1 overflow-auto whitespace-pre-wrap break-words rounded-control bg-surface-2 p-3 text-[13px] leading-relaxed text-fg" data-selectable>
          {view === 'result' || !currentDiff
            ? output
            : currentDiff.segments.map((segment, index) =>
                segment.kind === 'equal' ? (
                  <span key={index}>{segment.text}</span>
                ) : segment.kind === 'delete' ? (
                  <del key={index} className="rounded-sm bg-danger-soft text-danger">
                    {segment.text}
                  </del>
                ) : (
                  <ins key={index} className="rounded-sm bg-success-soft text-success no-underline">
                    {segment.text}
                  </ins>
                ),
              )}
        </div>
      </div>
    )

  return (
    <Modal
      open={job !== null}
      onOpenChange={(next) => !next && close()}
      title={job ? t('ai.title', { action: t(`ai.actions.${job.action}`) }) : ''}
      description={job && ready ? t('ai.hint') : undefined}
      closeLabel={t('ai.close')}
      size="lg"
      footer={footer}
    >
      <div className={`${BODY} px-5 pb-5`}>{body}</div>
    </Modal>
  )
}

function Notice({ text, danger }: { text: string; danger?: boolean }) {
  return <div className={`flex h-full items-center justify-center px-6 text-center text-[13px] ${danger ? 'text-danger' : 'text-fg-muted'}`}>{text}</div>
}

export interface AiSettingsDialogProps {
  open: boolean
  settings: AiSettings
  onOpenChange: (open: boolean) => void
  onChange: (settings: AiSettings) => void
}

/** 菜单中显示哪些动作、翻译的目标语言与自定义指令 */
export function AiSettingsDialog({ open, settings, onOpenChange, onChange }: AiSettingsDialogProps) {
  const { t } = usePlugin()
  const toggle = (action: AiAction, shown: boolean) =>
    onChange({ ...settings, hidden: shown ? settings.hidden.filter((a) => a !== action) : [...settings.hidden, action] })
  return (
    <Modal open={open} onOpenChange={onOpenChange} title={t('ai.settings.title')} description={t('ai.settings.hint')} closeLabel={t('ai.close')} size="sm">
      <div className="space-y-4 px-5 pb-5 text-[13px]">
        <div className="grid grid-cols-2 gap-2">
          {AI_ACTIONS.map((action) => (
            <Checkbox key={action} checked={!settings.hidden.includes(action)} onCheckedChange={(shown) => toggle(action, shown)}>
              {t(`ai.actions.${action}`)}
            </Checkbox>
          ))}
        </div>
        <label className="block space-y-1.5">
          <span className="text-fg-muted">{t('ai.settings.language')}</span>
          <Select value={settings.language} onValueChange={(language) => onChange({ ...settings, language })} options={AI_LANGUAGES.map((value) => ({ value, label: t(`ai.languages.${value}`) }))} />
        </label>
        <label className="block space-y-1.5">
          <span className="text-fg-muted">{t('ai.settings.instruction')}</span>
          <Input value={settings.instruction} onChange={(e) => onChange({ ...settings, instruction: e.target.value })} placeholder={t('ai.settings.instructionPlaceholder')} maxLength={500} />
        </label>
      </div>
    </Modal>
  )
}
