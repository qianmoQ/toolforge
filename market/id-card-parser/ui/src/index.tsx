import { useState, type ReactNode } from 'react'
import { Badge, Button, CodeEditor, DropdownMenu, Empty, Input, Panel, Switch, Tabs, toast } from '@toolforge/ui'
import { host, useDebouncedCall, usePlugin } from '@toolforge/plugin-ui-sdk'
import { ChevronDown, Download, IdCard, ListChecks, ShieldCheck } from 'lucide-react'
import { localToday, type Batch, type Issue, type Report, type Status } from './types'

type Tab = 'single' | 'batch'

const tone = (status: Status) => (status === 'valid' ? 'success' : status === 'unconfirmed' ? 'warning' : 'danger')

function StatusBadge({ status }: { status: Status }) {
  const { t } = usePlugin()
  return <Badge variant={tone(status)}>{t(`status.${status}`)}</Badge>
}

function Field({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex gap-3 py-1 text-[13px]">
      <span className="w-24 shrink-0 text-fg-subtle">{label}</span>
      <span className="min-w-0 flex-1 text-fg" data-selectable>
        {children}
      </span>
    </div>
  )
}

function IssueList({ issues }: { issues: Issue[] }) {
  const { t } = usePlugin()
  if (issues.length === 0) return null
  return (
    <ul className="space-y-1">
      {issues.map((issue, index) => (
        <li key={index} className="text-[13px] text-fg-muted">
          {t(`issues.${issue.code}`, issue.params)}
        </li>
      ))}
    </ul>
  )
}

function ReportCard({ report }: { report: Report }) {
  const { t } = usePlugin()
  const region = report.region
  const place = region ? [region.province, region.city, region.county].filter(Boolean).join(' · ') : ''
  return (
    <div className="space-y-3">
      <div className="flex flex-wrap items-center gap-2">
        <span className="font-mono text-base text-fg" data-selectable>
          {report.normalized ?? report.input}
        </span>
        <StatusBadge status={report.status} />
        {report.length === 15 && <Badge>{t('single.legacy')}</Badge>}
      </div>
      <div className="rounded-control border border-border px-3 py-2">
        {region && (
          <Field label={t('field.region')}>
            <span className="font-mono text-fg-muted">{region.code}</span> {place || t('field.unknownRegion')}
            {region.history.length > 1 && (
              <span className="mt-1 block text-xs text-fg-subtle">
                {t('field.history', {
                  names: region.history.map((h) => `${h.name}（${h.start ?? '…'}–${h.end ?? t('field.now')}）`).join('、'),
                })}
              </span>
            )}
          </Field>
        )}
        {report.birth && <Field label={t('field.birth')}>{t('field.birthValue', { date: report.birth, age: report.age })}</Field>}
        {report.gender && <Field label={t('field.gender')}>{t(`gender.${report.gender}`)}</Field>}
        {report.sequence && (
          <Field label={t('field.sequence')}>
            {report.sequence}
            <span className="ml-2 text-xs text-fg-subtle">{report.centenarian ? t('field.centenarian') : t('field.sequenceHint')}</span>
          </Field>
        )}
        {report.check && (
          <Field label={t('field.check')}>
            {report.check.ok ? t('field.checkOk', { digit: report.check.actual }) : t('field.checkBad', { expected: report.check.expected, actual: report.check.actual })}
          </Field>
        )}
      </div>
      <IssueList issues={report.issues} />
    </div>
  )
}

function Single() {
  const { t, errorMessage } = usePlugin()
  const [input, setInput] = useState('')
  const today = localToday()
  const { result, error } = useDebouncedCall<Report>(input.trim() ? 'parse' : null, { input, today }, [input, today])
  return (
    <Panel icon={<IdCard />} title={t('single.title')} className="h-full" bodyClassName="space-y-3 overflow-auto p-3">
      <Input value={input} onChange={(e) => setInput(e.target.value)} placeholder={t('single.placeholder')} aria-label={t('single.title')} className="font-mono" autoFocus />
      {!input.trim() ? (
        <Empty icon={<IdCard />} title={t('single.empty')} description={t('single.hint')} />
      ) : error ? (
        <p className="text-[13px] text-danger">{errorMessage(error)}</p>
      ) : (
        result && <ReportCard report={result} />
      )}
    </Panel>
  )
}

function BatchView() {
  const { t, call, errorMessage } = usePlugin()
  const [input, setInput] = useState('')
  const [mask, setMask] = useState(true)
  const today = localToday()
  const { result, error } = useDebouncedCall<Batch>(input.trim() ? 'batch' : null, { input, today }, [input, today])

  const exportCsv = async (target: 'copy' | 'save') => {
    try {
      const { csv } = await call<{ csv: string }>('export', { input, today, mask })
      if (target === 'copy') {
        await host.clipboard.writeText(csv)
        toast.success(t('batch.copied'))
        return
      }
      const path = await host.dialog.saveFile('id-numbers.csv', [{ name: 'CSV', extensions: ['csv'] }])
      if (!path) return
      await host.fs.writeText(path, `\uFEFF${csv}`)
      toast.success(t('batch.saved'))
    } catch (reason) {
      toast.error(errorMessage(reason))
    }
  }

  const summary = result?.summary
  return (
    <div className="grid h-full min-h-0 grid-cols-[minmax(240px,0.6fr)_minmax(0,1.4fr)] gap-3">
      <Panel icon={<ListChecks />} title={t('batch.input')} footer={<span>{t('batch.hint')}</span>}>
        <CodeEditor value={input} onChange={setInput} language="text" placeholder={t('batch.placeholder')} aria-label={t('batch.input')} />
      </Panel>
      <Panel
        icon={<IdCard />}
        title={t('batch.result')}
        extra={
          summary && (
            <span className="flex flex-wrap items-center gap-1.5">
              <Badge variant="success">{t('batch.valid', { count: summary.valid })}</Badge>
              {summary.unconfirmed > 0 && <Badge variant="warning">{t('batch.unconfirmed', { count: summary.unconfirmed })}</Badge>}
              {summary.invalid > 0 && <Badge variant="danger">{t('batch.invalid', { count: summary.invalid })}</Badge>}
              {summary.duplicates > 0 && <Badge>{t('batch.duplicates', { count: summary.duplicates })}</Badge>}
            </span>
          )
        }
        actions={
          <>
            <label className="flex items-center gap-1.5 text-xs text-fg-muted">
              {t('batch.mask')}
              <Switch checked={mask} onCheckedChange={setMask} aria-label={t('batch.mask')} />
            </label>
            <DropdownMenu
              trigger={
                <Button size="sm" disabled={!result || result.reports.length === 0}>
                  <Download />
                  {t('batch.export')}
                  <ChevronDown />
                </Button>
              }
              items={[
                { key: 'copy', label: t('batch.copyCsv'), onSelect: () => void exportCsv('copy') },
                { key: 'save', label: t('batch.saveCsv'), onSelect: () => void exportCsv('save') },
              ]}
            />
          </>
        }
        bodyClassName="overflow-auto"
      >
        {!input.trim() ? (
          <Empty icon={<ListChecks />} title={t('batch.empty')} description={t('batch.emptyHint')} />
        ) : error ? (
          <p className="p-3 text-[13px] text-danger">{errorMessage(error)}</p>
        ) : (
          <table className="w-full border-collapse text-xs">
            <thead className="sticky top-0 bg-surface-2 text-fg-muted">
              <tr>
                <th className="px-2 py-1.5 text-left font-medium">{t('table.number')}</th>
                <th className="px-2 py-1.5 text-left font-medium">{t('table.status')}</th>
                <th className="px-2 py-1.5 text-left font-medium">{t('table.region')}</th>
                <th className="px-2 py-1.5 text-left font-medium">{t('table.birth')}</th>
                <th className="px-2 py-1.5 text-left font-medium">{t('table.gender')}</th>
                <th className="px-2 py-1.5 text-left font-medium">{t('table.issues')}</th>
              </tr>
            </thead>
            <tbody>
              {result?.reports.map((report, index) => (
                <tr key={`${report.input}-${index}`} className="border-t border-border align-top">
                  <td className="px-2 py-1.5 font-mono text-fg" data-selectable>
                    {report.normalized ?? report.input}
                  </td>
                  <td className="px-2 py-1.5">
                    <StatusBadge status={report.status} />
                  </td>
                  <td className="px-2 py-1.5 text-fg">{report.region ? [report.region.province, report.region.city, report.region.county].filter(Boolean).join(' ') : ''}</td>
                  <td className="px-2 py-1.5 text-fg">{report.birth ? t('table.birthValue', { date: report.birth, age: report.age }) : ''}</td>
                  <td className="px-2 py-1.5 text-fg">{report.gender ? t(`gender.${report.gender}`) : ''}</td>
                  <td className="px-2 py-1.5 text-fg-muted">{report.issues.map((issue) => t(`issues.${issue.code}`, issue.params)).join('；')}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </Panel>
    </div>
  )
}

function IdCardParser() {
  const { t } = usePlugin()
  const [tab, setTab] = useState<Tab>('single')
  return (
    <div className="flex h-full min-h-0 flex-col gap-3">
      <div className="flex flex-wrap items-center gap-3">
        <Tabs<Tab>
          value={tab}
          onValueChange={setTab}
          aria-label={t('name')}
          items={[
            { value: 'single', label: t('tabs.single'), icon: <IdCard /> },
            { value: 'batch', label: t('tabs.batch'), icon: <ListChecks /> },
          ]}
        />
        <span className="flex items-center gap-1.5 text-xs text-fg-muted">
          <ShieldCheck className="size-3.5 text-success" />
          {t('privacy')}
        </span>
      </div>
      <div className="min-h-0 flex-1">
        <div className="h-full" hidden={tab !== 'single'}>
          <Single />
        </div>
        <div className="h-full" hidden={tab !== 'batch'}>
          <BatchView />
        </div>
      </div>
    </div>
  )
}

export default IdCardParser
