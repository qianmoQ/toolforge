import { useState } from 'react'
import { Button, CodeEditor, Input, Modal, Tooltip, toast } from '@toolforge/ui'
import { host, usePlugin } from '@toolforge/plugin-ui-sdk'
import { Download, Pencil, Plus, Trash2, Upload } from 'lucide-react'

export interface CustomPreset {
  name: string
  instruction: string
}

const PRESET_FILES = [{ name: 'JSON', extensions: ['json'] }]
const MAX_NAME = 40
const MAX_INSTRUCTION = 500

export interface CustomPresetsProps {
  presets: CustomPreset[]
  /** 当前选中的自定义预设名称；没有选中时为 null */
  selected: string | null
  onSelect: (name: string) => void
  onChange: (presets: CustomPreset[]) => void
}

/** 自定义创意写作预设：新建、编辑、删除，以及导入导出为 JSON 文件 */
export function CustomPresets({ presets, selected, onSelect, onChange }: CustomPresetsProps) {
  const { t, call, errorMessage } = usePlugin()
  /** 正在编辑的预设：null 为关闭，original 为空表示新建 */
  const [editing, setEditing] = useState<{ original: string | null; name: string; instruction: string } | null>(null)
  const current = presets.find((p) => p.name === selected) ?? null

  const name = editing?.name.trim() ?? ''
  const duplicate = editing !== null && name !== editing.original && presets.some((p) => p.name === name)
  const valid = editing !== null && name !== '' && editing.instruction.trim() !== '' && !duplicate

  const save = () => {
    if (!editing || !valid) return
    const next = { name, instruction: editing.instruction.trim() }
    onChange(editing.original === null ? [...presets, next] : presets.map((p) => (p.name === editing.original ? next : p)))
    onSelect(name)
    setEditing(null)
  }

  const remove = () => {
    if (!current) return
    onChange(presets.filter((p) => p.name !== current.name))
  }

  const exportFile = async () => {
    try {
      const { text } = await call<{ text: string }>('presets_export', { presets })
      const path = await host.dialog.saveFile('ai-writer-presets.json', PRESET_FILES)
      if (!path) return
      await host.fs.writeText(path, text)
      toast.success(t('presets.exported', { count: presets.length }))
    } catch (error) {
      toast.error(errorMessage(error))
    }
  }

  const importFile = async () => {
    try {
      const path = await host.dialog.openFile(PRESET_FILES)
      if (!path) return
      const imported = await call<{ presets: CustomPreset[]; skipped: number }>('presets_import', { text: await host.fs.readText(path) })
      // 同名预设以导入的为准
      const names = new Set(imported.presets.map((p) => p.name))
      onChange([...presets.filter((p) => !names.has(p.name)), ...imported.presets])
      toast.success(t('presets.imported', { count: imported.presets.length, skipped: imported.skipped }))
    } catch (error) {
      toast.error(errorMessage(error))
    }
  }

  return (
    <div className="space-y-2">
      <div className="flex items-center justify-between">
        <span className="text-xs font-medium text-fg-muted">{t('presets.title')}</span>
        <div className="flex items-center gap-0.5">
          <Tooltip content={t('presets.import')}>
            <Button size="icon-sm" variant="ghost" aria-label={t('presets.import')} onClick={() => void importFile()}>
              <Upload />
            </Button>
          </Tooltip>
          <Tooltip content={t('presets.export')}>
            <Button size="icon-sm" variant="ghost" aria-label={t('presets.export')} disabled={presets.length === 0} onClick={() => void exportFile()}>
              <Download />
            </Button>
          </Tooltip>
          <Tooltip content={t('presets.add')}>
            <Button size="icon-sm" variant="ghost" aria-label={t('presets.add')} onClick={() => setEditing({ original: null, name: '', instruction: '' })}>
              <Plus />
            </Button>
          </Tooltip>
        </div>
      </div>
      {presets.length === 0 ? (
        <p className="text-xs text-fg-subtle">{t('presets.empty')}</p>
      ) : (
        <div className="flex flex-wrap gap-1.5">
          {presets.map((preset) => (
            <Button key={preset.name} size="sm" variant={preset.name === selected ? 'primary' : 'outline'} onClick={() => onSelect(preset.name)}>
              {preset.name}
            </Button>
          ))}
        </div>
      )}
      {current && (
        <div className="flex items-center gap-1">
          <Button size="sm" variant="ghost" onClick={() => setEditing({ original: current.name, name: current.name, instruction: current.instruction })}>
            <Pencil />
            {t('presets.edit')}
          </Button>
          <Button size="sm" variant="ghost" onClick={remove}>
            <Trash2 />
            {t('presets.delete')}
          </Button>
        </div>
      )}
      <Modal
        open={editing !== null}
        onOpenChange={(open) => !open && setEditing(null)}
        title={editing?.original === null ? t('presets.addTitle') : t('presets.editTitle')}
        description={t('presets.hint')}
        closeLabel={t('presets.cancel')}
        size="md"
        footer={
          <>
            <Button onClick={() => setEditing(null)}>{t('presets.cancel')}</Button>
            <Button variant="primary" disabled={!valid} onClick={save}>
              {t('presets.save')}
            </Button>
          </>
        }
      >
        <div className="space-y-3 px-5 pb-5 text-[13px]">
          <label className="block space-y-1.5">
            <span className="text-fg-muted">{t('presets.name')}</span>
            <Input
              value={editing?.name ?? ''}
              onChange={(e) => editing && setEditing({ ...editing, name: e.target.value })}
              maxLength={MAX_NAME}
              invalid={duplicate}
              placeholder={t('presets.namePlaceholder')}
            />
            {duplicate && <span className="text-xs text-danger">{t('presets.duplicate')}</span>}
          </label>
          <div className="space-y-1.5">
            <span className="text-fg-muted">{t('presets.instruction')}</span>
            <div className="h-32 overflow-hidden rounded-control border border-border">
              <CodeEditor
                value={editing?.instruction ?? ''}
                onChange={(instruction) => editing && setEditing({ ...editing, instruction: instruction.slice(0, MAX_INSTRUCTION) })}
                language="text"
                lineWrapping
                placeholder={t('presets.instructionPlaceholder')}
                aria-label={t('presets.instruction')}
              />
            </div>
          </div>
        </div>
      </Modal>
    </div>
  )
}
