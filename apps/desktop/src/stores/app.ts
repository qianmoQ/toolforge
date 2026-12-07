import { invoke } from '@tauri-apps/api/core'
import { create } from 'zustand'
import type { Manifest } from '@toolforge/plugin-ui-sdk'
import { hasPluginResources, registerInstalled } from '../plugins/modules'
import { usePrefs } from './prefs'

export type Route =
  | { view: 'home' }
  | { view: 'tool'; pluginId: string }
  | { view: 'favorites' }
  | { view: 'recent' }
  | { view: 'history' }
  | { view: 'market' }
  | { view: 'models' }
  | { view: 'settings' }
  | { view: 'about' }

export const routeKey = (route: Route) => (route.view === 'tool' ? `tool:${route.pluginId}` : route.view)

export interface AppInfo {
  version: string
  os: string
  arch: string
  tauriVersion: string
  webviewVersion: string | null
  dataDir: string | null
  logDir: string | null
}

/// 在线插件后台加载进度（Rust 启动线程逐个编译，逐个推送）
export interface LoadProgress {
  total: number
  done: number
  finished: boolean
}

interface AppState {
  ready: boolean
  info: AppInfo | null
  plugins: Manifest[]
  /** 在线插件后台加载进度；null 表示没有在加载 */
  pluginProgress: LoadProgress | null
  favorites: string[]
  recent: string[]
  /** 打开的标签页（首个固定为首页，不可关闭） */
  tabs: Route[]
  activeTab: number
  paletteOpen: boolean
  /** 待交给工具的内容（带着内容打开工具时） */
  launch: { pluginId: string; text: string; label: string | null; seq: number } | null
  /** 退出确认框（Rust 请求的序号，0 表示未打开） */
  quitRequest: number
  setQuitRequest: (seq: number) => void
  load: () => Promise<void>
  /** 同步宿主已经可以使用的工具 */
  reloadPlugins: () => Promise<void>
  refreshPluginProgress: () => Promise<void>
  setPluginProgress: (progress: LoadProgress | null) => void
  navigate: (route: Route) => void
  closeTab: (index: number) => void
  closeOthers: (index: number) => void
  closeRight: (index: number) => void
  openTool: (pluginId: string) => void
  openToolWith: (pluginId: string, text: string, label?: string) => void
  takeLaunch: (pluginId: string) => { text: string; label: string | null } | null
  toggleFavorite: (pluginId: string) => Promise<void>
  setPaletteOpen: (open: boolean) => void
}

let pluginRefresh: Promise<void> | undefined
let refreshRequested = false
let progressRevision = 0

function withPlugins(state: AppState, plugins: Manifest[]) {
  const ids = new Set(plugins.map((plugin) => plugin.id))
  const tabs = state.tabs.filter((tab) => tab.view !== 'tool' || ids.has(tab.pluginId))
  if (tabs.length === state.tabs.length) return { plugins }
  return { plugins, tabs, activeTab: Math.max(0, tabs.indexOf(state.tabs[state.activeTab])) }
}

export const useApp = create<AppState>((set, get) => ({
  ready: false,
  info: null,
  plugins: [],
  pluginProgress: null,
  favorites: [],
  recent: [],
  tabs: [{ view: 'home' }],
  activeTab: 0,
  paletteOpen: false,
  launch: null,
  quitRequest: 0,
  setQuitRequest: (quitRequest) => set({ quitRequest }),

  load: async () => {
    const [info, favorites, recent] = await Promise.all([
      invoke<AppInfo>('app_info'),
      invoke<string[]>('favorites_list'),
      invoke<string[]>('recent_list'),
    ])
    set({ info, favorites, recent, ready: true })
    await Promise.all([get().reloadPlugins(), get().refreshPluginProgress()])
    // 首次启动时把现有工具记为已看过，之后新增或更新的工具在工具市场中标出
    const prefs = usePrefs.getState()
    if (!prefs.seenVersions) prefs.markToolsSeen(get().plugins)
  },

  reloadPlugins: () => {
    refreshRequested = true
    pluginRefresh ??= (async () => {
      try {
        while (refreshRequested) {
          refreshRequested = false
          const plugins = await invoke<Manifest[]>('plugin_list')
          // 新在线工具的界面资源在后台注册，内置和已打开的工具可以继续使用。
          const previous = new Map(get().plugins.map((plugin) => [plugin.id, plugin]))
          const publishAvailable = () => {
            const available = plugins.flatMap((plugin) => {
              if (hasPluginResources(plugin)) return [plugin]
              const existing = previous.get(plugin.id)
              return existing ? [existing] : []
            })
            set((state) => withPlugins(state, available))
          }
          publishAvailable()
          await registerInstalled(plugins, publishAvailable)
        }
      } finally {
        pluginRefresh = undefined
      }
    })()
    return pluginRefresh
  },

  refreshPluginProgress: async () => {
    const revision = progressRevision
    const progress = await invoke<LoadProgress>('plugin_load_progress').catch(() => null)
    if (revision === progressRevision) get().setPluginProgress(progress)
  },

  setPluginProgress: (progress) => {
    progressRevision += 1
    set({ pluginProgress: progress?.finished ? null : progress })
  },

  navigate: (route) =>
    set((state) => {
      const index = state.tabs.findIndex((tab) => routeKey(tab) === routeKey(route))
      if (index >= 0) {
        return { activeTab: index, paletteOpen: false }
      }
      return { tabs: [...state.tabs, route], activeTab: state.tabs.length, paletteOpen: false }
    }),

  closeTab: (index) =>
    set((state) => {
      const tab = state.tabs[index]
      if (!tab || tab.view === 'home') return state
      const tabs = state.tabs.filter((_, i) => i !== index)
      let activeTab = state.activeTab
      if (index < state.activeTab) activeTab -= 1
      else if (index === state.activeTab) activeTab = Math.min(activeTab, tabs.length - 1)
      return { tabs, activeTab }
    }),

  closeOthers: (index) =>
    set((state) => {
      if (!state.tabs[index]) return state
      const tabs = state.tabs.filter((_, i) => i === 0 || i === index)
      return { tabs, activeTab: tabs.length - 1 }
    }),

  closeRight: (index) =>
    set((state) => {
      if (!state.tabs[index]) return state
      const tabs = state.tabs.filter((_, i) => i <= index)
      const activeTab = Math.min(state.activeTab, tabs.length - 1)
      return { tabs, activeTab }
    }),

  openTool: (pluginId) => {
    const manifest = pluginById(get().plugins, pluginId)
    if (manifest) usePrefs.getState().markToolsSeen([manifest])
    get().navigate({ view: 'tool', pluginId })
    set((state) => ({
      recent: [pluginId, ...state.recent.filter((id) => id !== pluginId)].slice(0, 12),
    }))
    invoke('recent_touch', { pluginId }).catch(() => {})
  },

  openToolWith: (pluginId, text, label) => {
    set((state) => ({ launch: { pluginId, text, label: label ?? null, seq: (state.launch?.seq ?? 0) + 1 } }))
    get().openTool(pluginId)
  },

  takeLaunch: (pluginId) => {
    const launch = get().launch
    if (launch?.pluginId !== pluginId) return null
    set({ launch: null })
    return { text: launch.text, label: launch.label }
  },

  toggleFavorite: async (pluginId) => {
    const favored = await invoke<boolean>('favorite_toggle', { pluginId })
    const rest = get().favorites.filter((id) => id !== pluginId)
    set({ favorites: favored ? [pluginId, ...rest] : rest })
  },

  setPaletteOpen: (paletteOpen) => set({ paletteOpen }),
}))

export const pluginById = (plugins: Manifest[], id: string) => plugins.find((p) => p.id === id)
