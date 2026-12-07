import { useEffect, useState } from 'react'
import { Button, CodeEditor, Input, Panel, Progress, SegmentedControl, Select, Spinner, Switch, toast } from '@toolforge/ui'
import { CopyButton, ResourceItem, host, useLaunchInput, usePlugin, usePluginState, useResources } from '@toolforge/plugin-ui-sdk'
import { ArrowLeftRight, Brain, CheckCheck, Feather, FolderOpen, PenLine, Save, Sparkles, Square, TriangleAlert, Undo2, Wand2 } from 'lucide-react'
import { ChangeReview, type DiffOut } from './ChangeReview'
import { CustomPresets, type CustomPreset } from './CustomPresets'
import { ACTIONS, LANGUAGES, OCCASIONS, PRESETS, STYLES, SUMMARY_MODES, useGeneration, type Action, type Occasion, type Preset, type Style, type SummaryMode } from './useGeneration'

const MODELS = ['qwen2.5-1.5b-instruct', 'qwen2.5-0.5b-instruct'] as const
const TEXT_FILES = [{ name: 'Markdown / Text', extensions: ['md', 'markdown', 'txt'] }]

interface Settings {
  action: Action
  language: string
  instruction: string
  markdown: boolean
  /** 润色与改写的风格；none 表示保持原有语气 */
  style: Style | 'none'
  summary: SummaryMode
  model: string | null
  /** 文本加工或中文创意写作 */
  mode: 'edit' | 'creative'
  preset: Preset
  lineLength: 5 | 7
  occasion: Occasion
  /** 选中的自定义预设名称 */
  customName: string | null
}

const DEFAULTS: Settings = {
  action: 'polish',
  language: 'English',
  instruction: '',
  markdown: false,
  style: 'none',
  summary: 'paragraph',
  model: null,
  mode: 'edit',
  preset: 'acrostic',
  lineLength: 7,
  occasion: 'springFestival',
  customName: null,
}

type OutputView = 'result' | 'review'

const baseName = (path: string) => path.split(/[\\/]/).pop() ?? path

export function AiWriter() {
  const { t, call, errorMessage } = usePlugin()
  const resources = useResources()
  const generation = useGeneration()
  const [stored, setSettings] = usePluginState<Settings>('settings', DEFAULTS)
  // 旧版本保存的设置没有新字段
  const settings = { ...DEFAULTS, ...stored }
  const [input, setInput] = useState('')
  const [customPresets, setCustomPresets] = usePluginState<CustomPreset[]>('customPresets', [])
  /** 打开的文件：保存时默认写回这里 */
  const [file, setFile] = useState<string | null>(null)
  const [view, setView] = useState<OutputView>('result')
  /** 对比的原文：生成开始时的输入，之后修改输入不影响对比 */
  const [source, setSource] = useState('')
  const [diff, setDiff] = useState<DiffOut | null>(null)
  const [rejected, setRejected] = useState<number[]>([])
  const [merged, setMerged] = useState<string | null>(null)
  const update = (patch: Partial<Settings>) => setSettings((prev) => ({ ...DEFAULTS, ...prev, ...patch }))

  useLaunchInput((text) => {
    setInput(text)
    setFile(null)
  })

  const installed = MODELS.filter((id) => resources.get(id)?.installed)
  // 选中的模型被删除后回到「自动」：用已下载的最好的模型
  const model = settings.model && installed.includes(settings.model as (typeof MODELS)[number]) ? settings.model : null
  const ready = installed.length > 0
  const result = generation.result?.text ?? null

  useEffect(() => {
    if (generation.status === 'failed' && generation.error && generation.error.code !== 'task.cancelled') toast.error(errorMessage(generation.error))
  }, [generation.status, generation.error, errorMessage])

  // 结果出来后计算对比
  useEffect(() => {
    if (result === null || !source) return
    let alive = true
    call<DiffOut>('diff', { before: source, after: result })
      .then((out) => alive && setDiff(out))
      .catch((error) => alive && toast.error(errorMessage(error)))
    return () => {
      alive = false
    }
  }, [result, source, call, errorMessage])

  // 有改动被保留原文时，在 Rust 中重新拼出最终文本
  useEffect(() => {
    if (result === null || rejected.length === 0) return
    let alive = true
    call<{ text: string }>('merge', { before: source, after: result, rejected })
      .then((out) => alive && setMerged(out.text))
      .catch((error) => alive && toast.error(errorMessage(error)))
    return () => {
      alive = false
    }
  }, [result, source, rejected, call, errorMessage])

  /** 采纳后的最终文本 */
  const final = result === null ? null : rejected.length === 0 ? result : merged

  const creative = settings.mode === 'creative'
  const customPreset = settings.preset === 'custom' ? (customPresets.find((p) => p.name === settings.customName) ?? null) : null

  const run = () => {
    if (generation.running) return
    setView('result')
    if (creative) {
      setSource('')
      setDiff(null)
      setRejected([])
      setMerged(null)
      void generation.start(
        {
          preset: settings.preset,
          text: input,
          lineLength: settings.lineLength,
          occasion: settings.occasion,
          instruction: customPreset?.instruction,
          model: model ?? undefined,
        },
        'create',
      )
      return
    }
    if (!input.trim()) return
    setSource(input)
    setDiff(null)
    setRejected([])
    setMerged(null)
    void generation.start({
      action: settings.action,
      text: input,
      language: settings.language,
      instruction: settings.instruction,
      markdown: settings.markdown,
      style: settings.style === 'none' ? undefined : settings.style,
      summary: settings.summary,
      model: model ?? undefined,
    })
  }

  const openFile = async () => {
    try {
      const path = await host.dialog.openFile(TEXT_FILES)
      if (!path) return
      setInput(await host.fs.readText(path))
      setFile(path)
      update({ markdown: /\.(md|markdown)$/i.test(path) })
    } catch (error) {
      toast.error(errorMessage(error))
    }
  }

  const saveFile = async () => {
    if (final === null) return
    try {
      const path = await host.dialog.saveFile(file ?? 'result.md', TEXT_FILES)
      if (!path) return
      await host.fs.writeText(path, final)
      setFile(path)
      toast.success(t('output.saved', { name: baseName(path) }))
    } catch (error) {
      toast.error(errorMessage(error))
    }
  }

  const toggle = (id: number) => setRejected((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]))
  const allIds = diff?.parts.flatMap((part) => (part.kind === 'change' ? [part.id] : [])) ?? []

  const output = generation.running ? generation.partial : (final ?? '')
  const progress = generation.progress && generation.progress.total > 0 ? (generation.progress.done / generation.progress.total) * 100 : null
  const canRun =
    ready &&
    !generation.running &&
    (creative ? (settings.preset === 'custom' ? customPreset !== null : settings.preset === 'blessing' || input.trim().length > 0) : input.trim().length > 0 && (settings.action !== 'custom' || settings.instruction.trim().length > 0))
  const checks = creative ? (generation.result?.checks ?? []) : []
  const styled = settings.action === 'polish' || settings.action === 'rewrite'
  const reviewing = view === 'review' && diff !== null && !generation.running

  return (
    <div className="grid h-full min-h-0 grid-cols-[minmax(260px,300px)_minmax(0,1fr)] gap-3">
      <div className="flex min-h-0 flex-col gap-3 overflow-auto">
        <Panel icon={<Brain />} title={t('model.title')} className="shrink-0" bodyClassName="space-y-2 p-3">
          {MODELS.map((id) => (
            <ResourceItem
              key={id}
              resources={resources}
              id={id}
              selected={installed.includes(id) && (model ?? installed[0]) === id}
              onSelect={installed.includes(id) ? () => update({ model: id }) : undefined}
            />
          ))}
          <p className="text-[11px] text-fg-subtle">{t('model.hint')}</p>
        </Panel>
        <SegmentedControl
          value={settings.mode}
          onValueChange={(mode) => update({ mode })}
          options={[
            { value: 'edit', label: t('mode.edit') },
            { value: 'creative', label: t('mode.creative') },
          ]}
          aria-label={t('mode.label')}
          className="shrink-0"
        />
        {creative ? (
          <Panel icon={<Feather />} title={t('creative.title')} className="shrink-0" bodyClassName="space-y-3 p-3">
            <div className="grid grid-cols-3 gap-1.5">
              {PRESETS.map((preset) => (
                <Button key={preset} size="sm" variant={settings.preset === preset ? 'primary' : 'outline'} onClick={() => update({ preset })}>
                  {t(`creative.presets.${preset}`)}
                </Button>
              ))}
            </div>
            <p className="line-clamp-3 text-xs text-fg-muted">{customPreset ? customPreset.instruction : t(`creative.hints.${settings.preset}`)}</p>
            {settings.preset === 'acrostic' && (
              <SegmentedControl
                size="sm"
                value={String(settings.lineLength)}
                onValueChange={(value) => update({ lineLength: value === '5' ? 5 : 7 })}
                options={[
                  { value: '5', label: t('creative.five') },
                  { value: '7', label: t('creative.seven') },
                ]}
                aria-label={t('creative.lineLength')}
              />
            )}
            <CustomPresets
              presets={customPresets}
              selected={settings.preset === 'custom' ? settings.customName : null}
              onSelect={(customName) => update({ preset: 'custom', customName })}
              onChange={(next) => {
                setCustomPresets(next)
                if (settings.preset === 'custom' && !next.some((p) => p.name === settings.customName)) update({ preset: 'acrostic', customName: null })
              }}
            />
            {settings.preset === 'blessing' && (
              <Select value={settings.occasion} onValueChange={(occasion) => update({ occasion })} options={OCCASIONS.map((value) => ({ value, label: t(`creative.occasions.${value}`) }))} />
            )}
          </Panel>
        ) : (
          <Panel icon={<Wand2 />} title={t('action.title')} className="shrink-0" bodyClassName="space-y-3 p-3">
            <div className="grid grid-cols-2 gap-1.5">
              {ACTIONS.map((action) => (
                <Button key={action} size="sm" variant={settings.action === action ? 'primary' : 'outline'} onClick={() => update({ action })}>
                  {t(`actions.${action}`)}
                </Button>
              ))}
            </div>
            <p className="text-xs text-fg-muted">{t(`actionHints.${settings.action}`)}</p>
            {styled && (
              <Select
                value={settings.style}
                onValueChange={(style) => update({ style })}
                options={[{ value: 'none' as const, label: t('styles.none') }, ...STYLES.map((value) => ({ value, label: t(`styles.${value}`) }))]}
              />
            )}
            {settings.action === 'summarize' && (
              <SegmentedControl
                size="sm"
                value={settings.summary}
                onValueChange={(summary) => update({ summary })}
                options={SUMMARY_MODES.map((value) => ({ value, label: t(`summary.${value}`) }))}
                aria-label={t('summary.label')}
              />
            )}
            {settings.action === 'translate' && (
              <Select
                value={settings.language}
                onValueChange={(language) => update({ language })}
                options={LANGUAGES.map((value) => ({ value, label: t(`languages.${value}`) }))}
              />
            )}
            {settings.action === 'custom' && (
              <Input value={settings.instruction} onChange={(e) => update({ instruction: e.target.value })} placeholder={t('action.instruction')} aria-label={t('action.instruction')} maxLength={500} />
            )}
            <label className="flex items-center justify-between gap-2 text-[13px] text-fg">
              {t('action.markdown')}
              <Switch checked={settings.markdown} onCheckedChange={(markdown) => update({ markdown })} aria-label={t('action.markdown')} />
            </label>
          </Panel>
        )}
      </div>
      <div className="grid min-h-0 grid-rows-2 gap-3">
        <Panel
          icon={<PenLine />}
          title={creative ? t(`creative.inputs.${settings.preset}`) : file ? baseName(file) : t('input.title')}
          extra={<span className="text-xs text-fg-subtle">{t('input.count', { count: input.length })}</span>}
          actions={
            <>
              {!creative && (
                <Button size="sm" onClick={() => void openFile()} disabled={generation.running}>
                  <FolderOpen />
                  {t('input.open')}
                </Button>
              )}
              {generation.running ? (
                <Button size="sm" onClick={generation.cancel}>
                  <Square />
                  {t('run.stop')}
                </Button>
              ) : (
                <Button size="sm" variant="primary" disabled={!canRun} onClick={run}>
                  <Sparkles />
                  {creative && generation.result ? t('creative.again') : t('run.start')}
                </Button>
              )}
            </>
          }
          footer={!ready ? <span className="text-warning">{t('model.needed')}</span> : <span>{creative ? t('creative.footer') : t('input.footer')}</span>}
        >
          <CodeEditor value={input} onChange={setInput} language={settings.markdown ? 'markdown' : 'text'} lineWrapping placeholder={creative ? t(`creative.placeholders.${settings.preset}`) : t('input.placeholder')} aria-label={t('input.title')} />
        </Panel>
        <Panel
          icon={<Sparkles />}
          title={t('output.title')}
          extra={
            generation.running ? (
              <span className="flex items-center gap-1.5 text-xs text-fg-subtle">
                <Spinner className="size-3" />
                {t(`stages.${generation.stage ?? 'ai.load'}`)}
              </span>
            ) : generation.result ? (
              <span className="flex items-center gap-2">
                {!creative && (
                  <SegmentedControl
                    size="sm"
                    value={view}
                    onValueChange={setView}
                    options={[
                      { value: 'result', label: t('output.viewResult') },
                      { value: 'review', label: t('output.viewReview', { count: diff?.changes ?? 0 }) },
                    ]}
                    aria-label={t('output.view')}
                  />
                )}
                <span className="text-xs text-fg-subtle">
                  {t('output.stats', { tokens: generation.result.tokens, seconds: (generation.result.elapsedMs / 1000).toFixed(1) })}
                  {generation.result.truncated && ` · ${t('output.truncated')}`}
                </span>
              </span>
            ) : null
          }
          actions={
            final !== null &&
            !generation.running && (
              <>
                {reviewing && (
                  <Button size="sm" variant="ghost" onClick={() => setRejected(rejected.length === 0 ? allIds : [])}>
                    {rejected.length === 0 ? <Undo2 /> : <CheckCheck />}
                    {rejected.length === 0 ? t('review.rejectAll') : t('review.acceptAll')}
                  </Button>
                )}
                <Button size="sm" onClick={() => setInput(final)}>
                  <ArrowLeftRight />
                  {t('output.useAsInput')}
                </Button>
                <Button size="sm" onClick={() => void saveFile()}>
                  <Save />
                  {t('output.save')}
                </Button>
                <CopyButton text={final} />
              </>
            )
          }
          footer={
            generation.running ? (
              <Progress value={generation.stage === 'ai.load' ? null : progress} />
            ) : reviewing ? (
              <span>{t('review.hint', { accepted: (diff?.changes ?? 0) - rejected.length, total: diff?.changes ?? 0 })}</span>
            ) : creative && generation.result ? (
              <span className="flex flex-wrap items-center gap-x-3 gap-y-1">
                <span>{t('creative.notice')}</span>
                {checks.map((check, index) => (
                  <span key={index} className="inline-flex items-center gap-1 text-warning">
                    <TriangleAlert className="size-3" />
                    {t(`checks.${check.code}`, check.params)}
                  </span>
                ))}
              </span>
            ) : undefined
          }
        >
          {reviewing && diff ? (
            <ChangeReview diff={diff} rejected={rejected} onToggle={toggle} />
          ) : (
            <CodeEditor value={output} readOnly language={settings.markdown ? 'markdown' : 'text'} lineWrapping placeholder={t('output.placeholder')} aria-label={t('output.title')} />
          )}
        </Panel>
      </div>
    </div>
  )
}
