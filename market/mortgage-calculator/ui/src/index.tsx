import type { ReactNode } from 'react'
import { Button, DropdownMenu, Input, NumberInput, Panel, SegmentedControl, Select, Switch, Tooltip, toast } from '@toolforge/ui'
import { host, useDebouncedCall, usePlugin, usePluginState } from '@toolforge/plugin-ui-sdk'
import { Calculator, ChevronDown, Download, Landmark, Plus, Table, Trash2, TrendingDown } from 'lucide-react'
import { Chart } from './Chart'
import { DEFAULT_FORM, money, toArgs, type Form, type Kind, type LoanType, type Method, type Plan, type PrepayComparison, type Strategy } from './types'

function Label({ text, children }: { text: string; children: ReactNode }) {
  return (
    <label className="block space-y-1.5">
      <span className="text-xs text-fg-muted">{text}</span>
      {children}
    </label>
  )
}

function Stat({ label, value, hint }: { label: string; value: string; hint?: string }) {
  return (
    <div className="min-w-0 rounded-control border border-border px-3 py-2">
      <p className="text-xs text-fg-muted">{label}</p>
      <p className="truncate text-base font-semibold text-fg" data-selectable>
        {value}
      </p>
      {hint && <p className="mt-0.5 text-[11px] text-fg-subtle">{hint}</p>}
    </div>
  )
}

function MortgageCalculator() {
  const { t, call, errorMessage } = usePlugin()
  const [stored, setForm] = usePluginState<Form>('form', DEFAULT_FORM)
  const form = { ...DEFAULT_FORM, ...stored }
  const update = (patch: Partial<Form>) => setForm((prev) => ({ ...DEFAULT_FORM, ...prev, ...patch }))
  const args = toArgs(form)
  const kinds = args.parts.map((p) => p.kind as Kind)
  const { result: plan, error } = useDebouncedCall<Plan>('plan', args, [JSON.stringify(args)])
  const prepayArgs = form.prepayOn && args.prepayments.length > 0 ? { ...args, prepayments: [], prepayment: args.prepayments[0] } : null
  const { result: comparison, error: prepayError } = useDebouncedCall<PrepayComparison>(prepayArgs ? 'prepay' : null, prepayArgs, [JSON.stringify(prepayArgs)])

  const kindLabel = (kind: Kind) => t(`kind.${kind}`)
  const methodOptions = (['equalPayment', 'equalPrincipal'] as Method[]).map((value) => ({ value, label: t(`method.${value}`) }))
  const kindOptions = kinds.map((value) => ({ value, label: kindLabel(value) }))

  const exportCsv = async (target: 'copy' | 'save') => {
    try {
      const { csv } = await call<{ csv: string }>('export', args)
      if (target === 'copy') {
        await host.clipboard.writeText(csv)
        toast.success(t('schedule.copied'))
        return
      }
      const path = await host.dialog.saveFile('mortgage-schedule.csv', [{ name: 'CSV', extensions: ['csv'] }])
      if (!path) return
      await host.fs.writeText(path, csv)
      toast.success(t('schedule.saved'))
    } catch (reason) {
      toast.error(errorMessage(reason))
    }
  }

  const summary = plan?.summary
  const other = plan?.other
  const otherMethod: Method = form.method === 'equalPayment' ? 'equalPrincipal' : 'equalPayment'
  const interestDiff = summary && other ? other.totalInterest - summary.totalInterest : 0

  return (
    <div className="grid h-full min-h-0 grid-cols-[minmax(270px,320px)_minmax(0,1fr)] gap-3">
      <div className="flex min-h-0 flex-col gap-3 overflow-auto">
        <Panel icon={<Landmark />} title={t('loan.title')} className="shrink-0" bodyClassName="space-y-3 p-3">
          <SegmentedControl<LoanType>
            value={form.type}
            onValueChange={(type) => update({ type })}
            options={(['commercial', 'fund', 'combo'] as LoanType[]).map((value) => ({ value, label: t(`type.${value}`) }))}
            aria-label={t('loan.type')}
          />
          {form.type !== 'fund' && (
            <div className="grid grid-cols-2 gap-2">
              <Label text={t('loan.commercialAmount')}>
                <NumberInput value={form.commercialAmount} min={0} max={100_000} step={10} onValueChange={(commercialAmount) => update({ commercialAmount })} aria-label={t('loan.commercialAmount')} />
              </Label>
              <Label text={t('loan.commercialRate')}>
                <NumberInput value={form.commercialRate} min={0} max={36} step={0.05} onValueChange={(commercialRate) => update({ commercialRate })} aria-label={t('loan.commercialRate')} />
              </Label>
            </div>
          )}
          {form.type !== 'commercial' && (
            <div className="grid grid-cols-2 gap-2">
              <Label text={t('loan.fundAmount')}>
                <NumberInput value={form.fundAmount} min={0} max={100_000} step={10} onValueChange={(fundAmount) => update({ fundAmount })} aria-label={t('loan.fundAmount')} />
              </Label>
              <Label text={t('loan.fundRate')}>
                <NumberInput value={form.fundRate} min={0} max={36} step={0.05} onValueChange={(fundRate) => update({ fundRate })} aria-label={t('loan.fundRate')} />
              </Label>
            </div>
          )}
          <div className="grid grid-cols-2 gap-2">
            <Label text={t('loan.years')}>
              <NumberInput value={form.years} min={1} max={50} step={1} onValueChange={(years) => update({ years })} aria-label={t('loan.years')} />
            </Label>
            <Label text={t('loan.start')}>
              <Input value={form.start} onChange={(e) => update({ start: e.target.value })} placeholder="YYYY-MM" aria-label={t('loan.start')} />
            </Label>
          </div>
          <SegmentedControl<Method> value={form.method} onValueChange={(method) => update({ method })} options={methodOptions} aria-label={t('loan.method')} />
          <p className="text-[11px] text-fg-subtle">{t(`methodHint.${form.method}`)}</p>
        </Panel>

        <Panel
          icon={<TrendingDown />}
          title={t('rates.title')}
          className="shrink-0"
          bodyClassName="space-y-2 p-3"
          actions={
            <Tooltip content={t('rates.add')}>
              <Button size="icon-sm" variant="ghost" aria-label={t('rates.add')} onClick={() => update({ rateChanges: [...form.rateChanges, { kind: kinds[0] ?? 'commercial', month: 13, rate: form.commercialRate }] })}>
                <Plus />
              </Button>
            </Tooltip>
          }
        >
          {form.rateChanges.length === 0 && <p className="text-[11px] text-fg-subtle">{t('rates.hint')}</p>}
          {form.rateChanges.map((change, index) => {
            const set = (patch: Partial<typeof change>) => update({ rateChanges: form.rateChanges.map((c, i) => (i === index ? { ...c, ...patch } : c)) })
            return (
              <div key={index} className="flex items-end gap-1.5">
                {form.type === 'combo' && (
                  <Label text={t('rates.kind')}>
                    <Select size="sm" value={change.kind} onValueChange={(kind) => set({ kind })} options={kindOptions} />
                  </Label>
                )}
                <Label text={t('rates.month')}>
                  <NumberInput size="sm" value={change.month} min={1} max={form.years * 12} onValueChange={(month) => set({ month })} aria-label={t('rates.month')} />
                </Label>
                <Label text={t('rates.rate')}>
                  <NumberInput size="sm" value={change.rate} min={0} max={36} step={0.05} onValueChange={(rate) => set({ rate })} aria-label={t('rates.rate')} />
                </Label>
                <Tooltip content={t('rates.remove')}>
                  <Button size="icon-sm" variant="ghost" aria-label={t('rates.remove')} onClick={() => update({ rateChanges: form.rateChanges.filter((_, i) => i !== index) })}>
                    <Trash2 />
                  </Button>
                </Tooltip>
              </div>
            )
          })}
        </Panel>

        <Panel
          icon={<Calculator />}
          title={t('prepay.title')}
          className="shrink-0"
          bodyClassName="space-y-2 p-3"
          actions={<Switch checked={form.prepayOn} onCheckedChange={(prepayOn) => update({ prepayOn })} aria-label={t('prepay.title')} />}
        >
          {form.prepayOn ? (
            <>
              <div className="grid grid-cols-2 gap-2">
                <Label text={t('prepay.month')}>
                  <NumberInput value={form.prepayMonth} min={1} max={form.years * 12 - 1} onValueChange={(prepayMonth) => update({ prepayMonth })} aria-label={t('prepay.month')} />
                </Label>
                <Label text={t('prepay.amount')}>
                  <NumberInput value={form.prepayAmount} min={0.01} max={100_000} step={1} onValueChange={(prepayAmount) => update({ prepayAmount })} aria-label={t('prepay.amount')} />
                </Label>
              </div>
              {form.type === 'combo' && (
                <Label text={t('prepay.kind')}>
                  <Select value={form.prepayKind} onValueChange={(prepayKind) => update({ prepayKind })} options={kindOptions} />
                </Label>
              )}
              <Label text={t('prepay.strategy')}>
                <SegmentedControl<Strategy>
                  value={form.prepayStrategy}
                  onValueChange={(prepayStrategy) => update({ prepayStrategy })}
                  options={(['shortenTerm', 'reducePayment'] as Strategy[]).map((value) => ({ value, label: t(`strategy.${value}`) }))}
                  aria-label={t('prepay.strategy')}
                />
              </Label>
            </>
          ) : (
            <p className="text-[11px] text-fg-subtle">{t('prepay.hint')}</p>
          )}
        </Panel>
      </div>

      <div className="flex min-h-0 flex-col gap-3">
        <Panel icon={<Calculator />} title={t('summary.title')} className="shrink-0" bodyClassName="space-y-3 p-3">
          {error ? (
            <p className="text-[13px] text-danger">{errorMessage(error)}</p>
          ) : (
            summary &&
            other && (
              <>
                <div className="grid grid-cols-2 gap-2 lg:grid-cols-4">
                  <Stat
                    label={form.method === 'equalPayment' ? t('summary.monthly') : t('summary.firstMonth')}
                    value={money(summary.firstPayment)}
                    hint={form.method === 'equalPrincipal' ? t('summary.lastMonth', { amount: money(summary.lastPayment) }) : undefined}
                  />
                  <Stat label={t('summary.interest')} value={money(summary.totalInterest)} />
                  <Stat label={t('summary.total')} value={money(summary.totalPayment)} />
                  <Stat label={t('summary.months')} value={t('summary.monthsValue', { count: summary.months, years: (summary.months / 12).toFixed(1) })} />
                </div>
                <p className="text-xs text-fg-muted">
                  {t(interestDiff >= 0 ? 'summary.otherMore' : 'summary.otherLess', {
                    method: t(`method.${otherMethod}`),
                    diff: money(Math.abs(interestDiff)),
                    first: money(other.firstPayment),
                  })}
                </p>
                {plan && <Chart rows={plan.rows} />}
              </>
            )
          )}
        </Panel>

        {form.prepayOn && (
          <Panel icon={<TrendingDown />} title={t('prepay.compare')} className="shrink-0" bodyClassName="p-3">
            {prepayError ? (
              <p className="text-[13px] text-danger">{errorMessage(prepayError)}</p>
            ) : (
              comparison && (
                <div className="grid grid-cols-2 gap-2">
                  {(['shortenTerm', 'reducePayment'] as Strategy[]).map((strategy) => {
                    const scenario = comparison[strategy]
                    return (
                      <div key={strategy} className="rounded-control border border-border px-3 py-2 text-[13px]">
                        <p className="font-medium text-fg">{t(`strategy.${strategy}`)}</p>
                        <p className="mt-1 text-success">{t('prepay.saved', { amount: money(scenario.interestSaved) })}</p>
                        <p className="text-fg-muted">
                          {strategy === 'shortenTerm'
                            ? t('prepay.shorter', { count: scenario.partMonthsSaved })
                            : t('prepay.nextPayment', { amount: money(scenario.nextPayment ?? 0) })}
                        </p>
                      </div>
                    )
                  })}
                </div>
              )
            )}
          </Panel>
        )}

        <Panel
          icon={<Table />}
          title={t('schedule.title')}
          className="min-h-0 flex-1"
          bodyClassName="overflow-auto"
          actions={
            <DropdownMenu
              trigger={
                <Button size="sm" disabled={!plan}>
                  <Download />
                  {t('schedule.export')}
                  <ChevronDown />
                </Button>
              }
              items={[
                { key: 'copy', label: t('schedule.copyCsv'), onSelect: () => void exportCsv('copy') },
                { key: 'save', label: t('schedule.saveCsv'), onSelect: () => void exportCsv('save') },
              ]}
            />
          }
        >
          <table className="w-full border-collapse text-xs tabular-nums">
            <thead className="sticky top-0 bg-surface-2 text-fg-muted">
              <tr>
                <th className="px-2 py-1.5 text-left font-medium">{t('schedule.n')}</th>
                <th className="px-2 py-1.5 text-left font-medium">{t('schedule.date')}</th>
                <th className="px-2 py-1.5 text-right font-medium">{t('schedule.payment')}</th>
                <th className="px-2 py-1.5 text-right font-medium">{t('schedule.principal')}</th>
                <th className="px-2 py-1.5 text-right font-medium">{t('schedule.interest')}</th>
                <th className="px-2 py-1.5 text-right font-medium">{t('schedule.balance')}</th>
              </tr>
            </thead>
            <tbody>
              {plan?.rows.map((row) => (
                <tr key={row.n} className="border-t border-border">
                  <td className="px-2 py-1 text-fg-muted">{row.n}</td>
                  <td className="px-2 py-1 text-fg-muted">{row.date ?? ''}</td>
                  <td className="px-2 py-1 text-right text-fg">{money(row.payment)}</td>
                  <td className="px-2 py-1 text-right text-fg">{money(row.principal)}</td>
                  <td className="px-2 py-1 text-right text-fg">{money(row.interest)}</td>
                  <td className="px-2 py-1 text-right text-fg">
                    {money(row.balance)}
                    {row.prepaid > 0 && <span className="ml-1 text-success">{t('schedule.prepaid', { amount: money(row.prepaid) })}</span>}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </Panel>
      </div>
    </div>
  )
}

export default MortgageCalculator
