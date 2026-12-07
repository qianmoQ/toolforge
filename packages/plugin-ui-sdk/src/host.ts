import { invoke } from '@tauri-apps/api/core'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import { readText, writeText } from '@tauri-apps/plugin-clipboard-manager'
import { open, save } from '@tauri-apps/plugin-dialog'
import type { ResourceStatus } from './resources'
import { toAppError } from './types'

export interface FileFilter {
  name: string
  extensions: string[]
}

const wrap = async <T,>(promise: Promise<T>): Promise<T> => {
  try {
    return await promise
  } catch (error) {
    throw toAppError(error)
  }
}

/** 打开工具；工具不存在时返回 false */
export type ToolOpener = (pluginId: string, text?: string) => boolean

let toolOpener: ToolOpener | null = null

/** 由宿主应用启动时注册打开工具的方式，插件不需要调用 */
export function registerToolOpener(opener: ToolOpener) {
  toolOpener = opener
}

/**
 * 宿主提供给插件的能力。插件不直接使用 Tauri API，便于宿主统一做权限控制，
 * 也让插件在后续迁移到沙箱运行时无需改动。
 */
export const host = {
  /** 用系统浏览器打开 http(s) 链接 */
  openUrl: (url: string) => wrap(invoke<void>('app_open_url', { url })),
  /** 在系统文件管理器中显示文件 */
  revealPath: (path: string) => wrap(invoke<void>('app_reveal_path', { path })),
  /**
   * 打开另一个工具，可带上要填入的文本（同命令面板的推荐）；工具不存在时返回 false。
   * 应用 0.2.6 起提供，在更早的应用中是 undefined，调用前先判断是否存在
   */
  openTool: (pluginId: string, text?: string) => toolOpener?.(pluginId, text) ?? false,
  /**
   * 查询某个插件声明的资源（模型等）是否已下载；插件不存在时抛出错误。
   * 应用 0.2.6 起提供，调用前先判断是否存在
   */
  resources: (pluginId: string) => wrap(invoke<ResourceStatus[]>('resource_list', { pluginId })),
  clipboard: {
    readText: () => wrap(readText()),
    writeText: (text: string) => wrap(writeText(text)),
    /**
     * 把 PNG 图片写入剪贴板。应用 0.2.6 起提供：插件界面由宿主共享 SDK，
     * 在更早的应用中运行时这里是 undefined，调用前先判断是否存在
     */
    writeImage: (png: Uint8Array | ArrayBuffer) => wrap(invoke<void>('clipboard_write_png', png)),
  },
  dialog: {
    /** 选择单个文件，取消时返回 null */
    openFile: (filters?: FileFilter[]) =>
      wrap(open({ multiple: false, directory: false, filters })) as Promise<string | null>,
    /** 选择多个文件，取消时返回空数组 */
    openFiles: async (filters?: FileFilter[]) => {
      const picked = await wrap(open({ multiple: true, directory: false, filters }))
      return picked ?? []
    },
    /** 选择目录，取消时返回 null */
    openDirectory: () => wrap(open({ multiple: false, directory: true })) as Promise<string | null>,
    saveFile: (defaultPath?: string, filters?: FileFilter[]) => wrap(save({ defaultPath, filters })),
  },
  /**
   * 监听从系统拖入窗口的文件；返回取消监听函数。
   * `over` 表示文件正悬停在窗口上方，用于展示拖放高亮。
   */
  onFileDrop: async (handlers: { drop: (paths: string[]) => void; over?: (hovering: boolean) => void }) =>
    getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (payload.type === 'drop') {
        handlers.over?.(false)
        handlers.drop(payload.paths)
      } else if (payload.type === 'enter' || payload.type === 'over') {
        handlers.over?.(true)
      } else {
        handlers.over?.(false)
      }
    }),
  fs: {
    readText: (path: string) => wrap(invoke<string>('fs_read_text', { path })),
    writeText: (path: string, text: string) => wrap(invoke<void>('fs_write_text', { path, text })),
  },
}
