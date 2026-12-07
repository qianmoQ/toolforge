import { useCallback, useEffect, useMemo, useState } from 'react'
import { Badge, Button, Checkbox, Empty, Modal, Progress, SegmentedControl, Spinner, toast } from '@toolforge/ui'
import { formatBytes, host, startResourceDownload, useErrorMessage, type Manifest, type ResourceStatus } from '@toolforge/plugin-ui-sdk'
import { Channel, invoke } from '@tauri-apps/api/core'
import { Brain, CloudDownload, FolderInput, FolderOpen, RefreshCw, RotateCcw, SquareArrowOutUpRight, Trash2 } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { ToolTile } from '../plugins/ToolIcon'
import { usePluginText } from '../plugins/usePluginText'
import { pluginById, useApp } from '../stores/app'
import { Page, Section } from './Page'

/** 宿主返回的资源状态比 SDK 的类型多两个字段 */
interface Status extends ResourceStatus {
  outdated: boolean
  onDisk: number
}

interface Overview {
  root: string
  isDefault: boolean
  plugins: { pluginId: string; resources: Status[] }[]
  orphans: { pluginId: string; id: string; size: number }[]
}

type Filter = 'all' | 'downloaded' | 'available'

const key = (pluginId: string, id: string) => `${pluginId}\u0000${id}`

/**
 * 模型管理：所有工具声明的模型（资源）集中在这里查看、下载与删除，
 * 也能清理已卸载工具或旧版本留下的文件。下载以任务运行，显示在任务中心。
 */
export function Models() {
  const { t } = useTranslation()
  const errorMessage = useErrorMessage()
  const text = usePluginText()
  const plugins = useApp((s) => s.plugins)
  const openTool = useApp((s) => s.openTool)
  const [overview, setOverview] = useState<Overview | null>(null)
  const [filter, setFilter] = useState<Filter>('all')
  const [selected, setSelected] = useState<string[]>([])
  const [confirm, setConfirm] = useState<'selected' | 'orphans' | null>(null)
  const [deleting, setDeleting] = useState(false)
  /** 迁移存放位置：目标文件夹（null 表示迁回默认位置）、进度与是否正在进行 */
  const [move, setMove] = useState<{ directory: string | null; running: boolean; done: number; total: number } | null>(null)
  /** 正在下载的资源与进度（0–1，未知为 null） */
  const [downloads, setDownloads] = useState<Record<string, number | null>>({})

  const load = useCallback(
    () =>
      invoke<Overview>('resource_overview')
        .then(setOverview)
        .catch((error) => toast.error(errorMessage(error))),
    [errorMessage],
  )

  useEffect(() => {
    void load()
  }, [load])

  const name = (pluginId: string, id: string) => t(`resources.${id}.name`, { ns: pluginId, defaultValue: id })
  const description = (pluginId: string, id: string) => t(`resources.${id}.description`, { ns: pluginId, defaultValue: '' })

  const rows = useMemo(
    () =>
      (overview?.plugins ?? [])
        .map((group) => ({
          ...group,
          manifest: pluginById(plugins, group.pluginId),
          resources: group.resources.filter((r) =>
            filter === 'all' ? true : filter === 'downloaded' ? r.installed || r.onDisk > 0 : !r.installed,
          ),
        }))
        .filter((group) => group.resources.length > 0),
    [overview, plugins, filter],
  )

  const all = overview?.plugins.flatMap((g) => g.resources.map((r) => ({ pluginId: g.pluginId, ...r }))) ?? []
  const used = all.reduce((sum, r) => sum + r.onDisk, 0)
  const orphanSize = overview?.orphans.reduce((sum, o) => sum + o.size, 0) ?? 0
  const installedCount = all.filter((r) => r.installed).length
  // 只能选择占用了空间、且没有在下载的资源
  const deletable = new Set(all.filter((r) => r.onDisk > 0 && !(key(r.pluginId, r.id) in downloads)).map((r) => key(r.pluginId, r.id)))
  const chosen = selected.filter((k) => deletable.has(k))
  const chosenItems = all.filter((r) => chosen.includes(key(r.pluginId, r.id)))
  const chosenSize = chosenItems.reduce((sum, r) => sum + r.onDisk, 0)

  const toggle = (k: string, on: boolean) => setSelected((prev) => (on ? [...prev, k] : prev.filter((x) => x !== k)))

  const download = async (pluginId: string, id: string) => {
    const k = key(pluginId, id)
    setDownloads((prev) => ({ ...prev, [k]: null }))
    try {
      await startResourceDownload(pluginId, id, (event) => {
        if (event.type === 'progress' && event.total > 0) setDownloads((prev) => ({ ...prev, [k]: event.done / event.total }))
        if (event.type === 'finished') {
          setDownloads(({ [k]: _, ...rest }) => rest)
          if (event.status === 'failed' && event.error) toast.error(errorMessage(event.error))
          void load()
        }
      })
    } catch (error) {
      setDownloads(({ [k]: _, ...rest }) => rest)
      toast.error(errorMessage(error))
    }
  }

  const remove = async () => {
    setDeleting(true)
    try {
      if (confirm === 'orphans') {
        for (const orphan of overview?.orphans ?? []) {
          await invoke('resource_delete_orphan', { pluginId: orphan.pluginId, resourceId: orphan.id })
        }
      } else {
        for (const item of chosenItems) {
          await invoke('resource_delete', { pluginId: item.pluginId, resourceId: item.id })
        }
        setSelected([])
      }
      toast.success(t('models.deleted'))
      setConfirm(null)
    } catch (error) {
      toast.error(errorMessage(error))
    } finally {
      setDeleting(false)
      void load()
    }
  }

  const pickLocation = async () => {
    try {
      const directory = await host.dialog.openDirectory()
      if (directory) setMove({ directory, running: false, done: 0, total: 0 })
    } catch (error) {
      toast.error(errorMessage(error))
    }
  }

  const startMove = async () => {
    if (!move) return
    setMove({ ...move, running: true })
    const channel = new Channel<[number, number]>()
    channel.onmessage = ([done, total]) => setMove((prev) => prev && { ...prev, done, total })
    try {
      const result = await invoke<{ root: string; leftover: boolean }>('resource_relocate', { directory: move.directory, onProgress: channel })
      toast.success(t('models.move.done', { path: result.root }))
      if (result.leftover) toast.info(t('models.move.leftover'))
      setMove(null)
    } catch (error) {
      setMove((prev) => prev && { ...prev, running: false })
      toast.error(errorMessage(error))
    } finally {
      void load()
    }
  }

  const status = (r: Status, k: string) => {
    if (k in downloads) return <Badge variant="info">{t('models.downloading')}</Badge>
    if (r.installed) return <Badge variant="success">{t('models.installed')}</Badge>
    if (r.outdated) return <Badge variant="warning">{t('models.outdated')}</Badge>
    if (r.partial > 0) return <Badge>{t('models.partial', { percent: Math.floor((r.partial / r.size) * 100) })}</Badge>
    return <Badge>{t('models.notInstalled')}</Badge>
  }

  const confirmItems =
    confirm === 'orphans'
      ? (overview?.orphans ?? []).map((o) => ({ k: key(o.pluginId, o.id), label: `${o.id} · ${pluginById(plugins, o.pluginId) ? text(pluginById(plugins, o.pluginId) as Manifest, (pluginById(plugins, o.pluginId) as Manifest).name) : o.pluginId}`, size: o.size }))
      : chosenItems.map((r) => ({ k: key(r.pluginId, r.id), label: name(r.pluginId, r.id), size: r.onDisk }))

  return (
    <Page title={t('models.title')} description={t('models.description')}>
      <div className="mb-6 flex flex-wrap items-center gap-x-6 gap-y-3 rounded-card border border-border bg-surface px-5 shadow-card py-4">
        <div>
          <p className="text-xs text-fg-muted">{t('models.used')}</p>
          <p className="text-lg font-semibold text-fg">{formatBytes(used + orphanSize)}</p>
        </div>
        <div>
          <p className="text-xs text-fg-muted">{t('models.installedCount')}</p>
          <p className="text-lg font-semibold text-fg">{t('models.countOf', { count: installedCount, total: all.length })}</p>
        </div>
        <div className="min-w-0 flex-1">
          <p className="text-xs text-fg-muted">{t('models.location')}</p>
          <p className="truncate font-mono text-xs text-fg" title={overview?.root} data-selectable>
            {overview?.root ?? ''}
          </p>
        </div>
        <Button size="sm" disabled={!overview} onClick={() => overview && host.revealPath(overview.root).catch((error) => toast.error(errorMessage(error)))}>
          <FolderOpen />
          {t('models.reveal')}
        </Button>
        <Button size="sm" disabled={!overview || Object.keys(downloads).length > 0} onClick={() => void pickLocation()}>
          <FolderInput />
          {t('models.move.change')}
        </Button>
        {overview && !overview.isDefault && (
          <Button size="sm" variant="ghost" disabled={Object.keys(downloads).length > 0} onClick={() => setMove({ directory: null, running: false, done: 0, total: 0 })}>
            <RotateCcw />
            {t('models.move.reset')}
          </Button>
        )}
        <Button size="sm" variant="ghost" onClick={() => void load()} aria-label={t('models.refresh')}>
          <RefreshCw />
        </Button>
      </div>

      <div className="mb-3 flex flex-wrap items-center gap-3">
        <SegmentedControl
          size="sm"
          value={filter}
          onValueChange={setFilter}
          options={[
            { value: 'all', label: t('models.filter.all') },
            { value: 'downloaded', label: t('models.filter.downloaded') },
            { value: 'available', label: t('models.filter.available') },
          ]}
          aria-label={t('models.filter.label')}
        />
        {chosen.length > 0 && (
          <div className="ml-auto flex items-center gap-2">
            <span className="text-[13px] text-fg">{t('models.selected', { count: chosen.length, size: formatBytes(chosenSize) })}</span>
            <Button size="sm" variant="ghost" onClick={() => setSelected([])}>
              {t('models.clearSelection')}
            </Button>
            <Button size="sm" variant="danger" onClick={() => setConfirm('selected')}>
              <Trash2 />
              {t('models.deleteSelected')}
            </Button>
          </div>
        )}
      </div>

      {!overview ? (
        <div className="flex justify-center py-16">
          <Spinner />
        </div>
      ) : rows.length === 0 ? (
        <Empty icon={<Brain />} title={t('models.empty')} />
      ) : (
        rows.map((group) => (
          <Section key={group.pluginId} title={group.manifest ? text(group.manifest, group.manifest.name) : group.pluginId}>
            <div className="divide-y divide-border rounded-card border border-border bg-surface shadow-card">
              {group.resources.map((r) => {
                const k = key(group.pluginId, r.id)
                const progress = downloads[k]
                return (
                  <div key={r.id} className="flex items-center gap-4 px-5 py-3.5">
                    <Checkbox checked={chosen.includes(k)} disabled={!deletable.has(k)} onCheckedChange={(on) => toggle(k, on)} aria-label={name(group.pluginId, r.id)} />
                    {group.manifest && <ToolTile manifest={group.manifest} size="sm" />}
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="text-[13px] font-medium text-fg">{name(group.pluginId, r.id)}</span>
                        {status(r, k)}
                      </div>
                      {description(group.pluginId, r.id) && <p className="mt-0.5 text-xs text-fg-muted">{description(group.pluginId, r.id)}</p>}
                      <p className="mt-0.5 text-xs text-fg-subtle">
                        {formatBytes(r.size)}
                        {r.license && ` · ${r.license}`}
                        {r.installedAt && ` · ${t('models.installedAt', { date: new Date(r.installedAt).toLocaleDateString() })}`}
                        {r.onDisk > 0 && !r.installed && ` · ${t('models.onDisk', { size: formatBytes(r.onDisk) })}`}
                      </p>
                      {k in downloads && <Progress className="mt-2" value={progress === null ? null : (progress ?? 0) * 100} />}
                    </div>
                    {!r.installed && !(k in downloads) && (
                      <Button size="sm" variant={r.outdated ? 'primary' : 'outline'} onClick={() => void download(group.pluginId, r.id)}>
                        <CloudDownload />
                        {r.outdated ? t('models.update') : r.partial > 0 ? t('models.resume') : t('models.download')}
                      </Button>
                    )}
                    {group.manifest && (
                      <Button size="sm" variant="ghost" onClick={() => openTool(group.pluginId)}>
                        <SquareArrowOutUpRight />
                        {t('models.openTool')}
                      </Button>
                    )}
                  </div>
                )
              })}
            </div>
          </Section>
        ))
      )}

      {overview && overview.orphans.length > 0 && (
        <Section title={t('models.orphans.title')}>
          <div className="flex items-center gap-4 rounded-card border border-border bg-surface px-5 shadow-card py-4">
            <p className="flex-1 text-[13px] text-fg-muted">{t('models.orphans.description', { count: overview.orphans.length, size: formatBytes(orphanSize) })}</p>
            <Button size="sm" variant="danger" onClick={() => setConfirm('orphans')}>
              <Trash2 />
              {t('models.orphans.clean')}
            </Button>
          </div>
        </Section>
      )}

      <Modal
        open={confirm !== null}
        onOpenChange={(open) => !open && !deleting && setConfirm(null)}
        title={confirm === 'orphans' ? t('models.orphans.confirmTitle') : t('models.confirmTitle')}
        description={t('models.confirmHint')}
        closeLabel={t('common:close')}
        size="sm"
        footer={
          <>
            <Button onClick={() => setConfirm(null)} disabled={deleting}>
              {t('common:cancel')}
            </Button>
            <Button variant="danger" onClick={() => void remove()} disabled={deleting}>
              <Trash2 />
              {t('models.delete')}
            </Button>
          </>
        }
      >
        <div className="relative">
          <ul className="max-h-60 space-y-1 overflow-auto px-5 pb-5 text-[13px]">
            {confirmItems.map((item) => (
              <li key={item.k} className="flex justify-between gap-3">
                <span className="truncate text-fg">{item.label}</span>
                <span className="shrink-0 text-fg-muted">{formatBytes(item.size)}</span>
              </li>
            ))}
          </ul>
          {deleting && (
            <div className="absolute inset-0 flex items-center justify-center gap-2 bg-elevated/85 text-[13px] text-fg">
              <Spinner />
              {t('models.deleting')}
            </div>
          )}
        </div>
      </Modal>
      <Modal
        open={move !== null}
        onOpenChange={(open) => !open && !move?.running && setMove(null)}
        title={move?.directory === null ? t('models.move.resetTitle') : t('models.move.title')}
        description={t('models.move.hint', { size: formatBytes(used + orphanSize) })}
        closeLabel={t('common:close')}
        size="md"
        footer={
          move?.running ? (
            <Button onClick={() => void invoke('resource_relocate_cancel')}>{t('common:cancel')}</Button>
          ) : (
            <>
              <Button onClick={() => setMove(null)}>{t('common:cancel')}</Button>
              <Button variant="primary" onClick={() => void startMove()}>
                <FolderInput />
                {t('models.move.start')}
              </Button>
            </>
          )
        }
      >
        <div className="relative h-28 space-y-2 px-5 pb-5 text-[13px]">
          <p className="text-fg-muted">{t('models.move.from')}</p>
          <p className="truncate font-mono text-xs text-fg" title={overview?.root}>
            {overview?.root}
          </p>
          <p className="text-fg-muted">{t('models.move.to')}</p>
          <p className="truncate font-mono text-xs text-fg">{move?.directory === null ? t('models.move.defaultPlace') : `${move?.directory ?? ''}${move?.directory?.includes('\\') ? '\\' : '/'}ToolForge Models`}</p>
          {move?.running && (
            <div className="absolute inset-0 flex flex-col items-center justify-center gap-2 bg-elevated/90 px-5 text-fg">
              <div className="flex items-center gap-2">
                <Spinner />
                {t('models.move.moving', { done: formatBytes(move.done), total: formatBytes(move.total) })}
              </div>
              <Progress className="w-full" value={move.total > 0 ? (move.done / move.total) * 100 : null} />
            </div>
          )}
        </div>
      </Modal>
    </Page>
  )
}
