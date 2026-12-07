import { useTranslation } from 'react-i18next'
import { DropdownMenu, cn } from '@toolforge/ui'
import { X } from 'lucide-react'
import { usePluginText } from '../plugins/usePluginText'
import { pluginById, routeKey, useApp, type Route } from '../stores/app'

/** 标签标题：工具显示插件名，页面视图用导航文案 */
function tabLabel(route: Route, t: (key: string) => string, pluginName: (id: string) => string | null): string {
  switch (route.view) {
    case 'tool':
      return pluginName(route.pluginId) ?? route.pluginId
    case 'home':
      return t('nav.home')
    case 'favorites':
      return t('nav.favorites')
    case 'recent':
      return t('nav.recent')
    case 'history':
      return t('nav.history')
    case 'market':
      return t('nav.market')
    case 'models':
      return t('nav.models')
    case 'settings':
      return t('nav.settings')
    case 'about':
      return t('tabs.about')
  }
}

export function ToolTabs() {
  const { t } = useTranslation('app')
  const text = usePluginText()
  const tabs = useApp((s) => s.tabs)
  const activeTab = useApp((s) => s.activeTab)
  const navigate = useApp((s) => s.navigate)
  const closeTab = useApp((s) => s.closeTab)
  const closeOthers = useApp((s) => s.closeOthers)
  const closeRight = useApp((s) => s.closeRight)
  const plugins = useApp((s) => s.plugins)
  const pluginName = (id: string) => {
    const manifest = pluginById(plugins, id)
    return manifest ? text(manifest, manifest.name) : null
  }

  if (tabs.length <= 1) {
    return null
  }

  return (
    <div
      role="tablist"
      aria-label={t('tabs.label')}
      className="flex shrink-0 items-center gap-1 overflow-x-auto border-b border-border bg-surface px-2"
    >
      {tabs.map((tab, index) => {
        const active = index === activeTab
        const closable = tab.view !== 'home'
        const label = tabLabel(tab, (key) => t(key), pluginName)
        return (
          <div
            key={routeKey(tab)}
            className={cn(
              'group relative flex shrink-0 items-center gap-1 rounded-t-control border border-b-0 px-2.5 py-1.5 text-[12.5px]',
              active ? 'border-border bg-active text-fg' : 'border-transparent text-fg-muted hover:bg-hover',
            )}
            onContextMenu={(event) => {
              event.preventDefault()
              event.currentTarget.querySelector<HTMLButtonElement>('[data-tab-menu]')?.click()
            }}
          >
            <button
              type="button"
              role="tab"
              aria-selected={active}
              onClick={() => navigate(tab)}
              onMouseDown={(event) => {
                // 中键关闭
                if (event.button === 1 && closable) {
                  event.preventDefault()
                  closeTab(index)
                }
              }}
              className="max-w-44 truncate outline-none"
              title={label}
            >
              {label}
            </button>
            {closable && (
              <button
                type="button"
                aria-label={t('tabs.close', { name: label })}
                onClick={(event) => {
                  event.stopPropagation()
                  closeTab(index)
                }}
                className="rounded-sm p-0.5 text-fg-subtle opacity-0 outline-none hover:bg-active hover:text-fg group-hover:opacity-100 focus-visible:opacity-100"
              >
                <X className="size-3" />
              </button>
            )}
            <DropdownMenu
              trigger={
                <button
                  data-tab-menu
                  type="button"
                  aria-label={t('tabs.menu', { name: label })}
                  className="rounded-sm p-0.5 text-fg-subtle outline-none hover:bg-active hover:text-fg"
                >
                  {'⋯'}
                </button>
              }
              placement="bottom-start"
              items={[
                { key: 'close', label: t('tabs.close', { name: label }), disabled: !closable, onSelect: () => closeTab(index) },
                { key: 'closeOthers', label: t('tabs.closeOthers'), onSelect: () => closeOthers(index) },
                { key: 'closeRight', label: t('tabs.closeRight'), onSelect: () => closeRight(index) },
              ]}
            />
          </div>
        )
      })}
    </div>
  )
}
