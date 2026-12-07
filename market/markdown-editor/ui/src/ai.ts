import { useCallback, useEffect, useRef, useState } from 'react'
import { cancelTask, host, startTask, toAppError, type AppError, type TaskEvent } from '@toolforge/plugin-ui-sdk'

/** 内置的 AI 写作助手：模型在那里下载，生成也由它在本机完成 */
export const AI_WRITER_ID = 'org.devlive.toolforge.ai-writer'

export type AiAction = 'polish' | 'proofread' | 'rewrite' | 'shorten' | 'expand' | 'summarize' | 'translate' | 'custom'

export const AI_ACTIONS: AiAction[] = ['polish', 'proofread', 'rewrite', 'shorten', 'expand', 'summarize', 'translate', 'custom']

/** 翻译目标语言：值直接交给模型，显示名走翻译 */
export const AI_LANGUAGES = ['Simplified Chinese', 'Traditional Chinese', 'English', 'Japanese', 'Korean', 'French', 'German', 'Spanish', 'Russian'] as const

export interface AiSettings {
  /** 菜单中隐藏的动作 */
  hidden: AiAction[]
  language: string
  /** 自定义动作的指令；为空时菜单不显示自定义动作 */
  instruction: string
}

export const DEFAULT_AI_SETTINGS: AiSettings = { hidden: [], language: 'English', instruction: '' }

export const visibleActions = (settings: AiSettings) =>
  AI_ACTIONS.filter((action) => !settings.hidden.includes(action) && (action !== 'custom' || settings.instruction.trim() !== ''))

/** 摘要等动作的结果通常插在原文后面，而不是替换原文 */
export const prefersInsert = (action: AiAction) => action === 'summarize'

/**
 * AI 是否可用：unavailable 表示应用太旧或没有 AI 写作助手，missing 表示还没下载模型。
 * 打开对话框之前先查好，对话框首帧就是完整内容
 */
export type AiAvailability = 'unavailable' | 'missing' | 'ready'

export const aiSupported = () => typeof host.resources === 'function' && typeof host.openTool === 'function'

export async function checkAi(): Promise<AiAvailability> {
  if (!aiSupported()) return 'unavailable'
  try {
    const resources = await host.resources(AI_WRITER_ID)
    return resources.some((r) => r.installed) ? 'ready' : 'missing'
  } catch {
    return 'unavailable'
  }
}

export interface AiRequest {
  action: AiAction
  text: string
  language?: string
  instruction?: string
}

export interface AiOutput {
  text: string
  model: string
  tokens: number
  elapsedMs: number
  truncated: boolean
}

export interface GenerationState {
  status: 'idle' | 'running' | 'succeeded' | 'failed' | 'cancelled'
  stage: string | null
  progress: { done: number; total: number } | null
  /** 生成中的文本 */
  partial: string
  result: AiOutput | null
  error: AppError | null
}

const IDLE: GenerationState = { status: 'idle', stage: null, progress: null, partial: '', result: null, error: null }

/** 以任务方式运行 AI 写作助手的 generate，读取流式输出；卸载或重新开始时丢弃旧任务的事件 */
export function useAiGeneration() {
  const [state, setState] = useState<GenerationState>(IDLE)
  const taskId = useRef<string | null>(null)
  const run = useRef(0)

  useEffect(
    () => () => {
      run.current++
      if (taskId.current) void cancelTask(taskId.current)
    },
    [],
  )

  const start = useCallback(async (request: AiRequest) => {
    if (taskId.current) void cancelTask(taskId.current)
    const mine = ++run.current
    taskId.current = null
    setState({ ...IDLE, status: 'running' })
    const onEvent = (event: TaskEvent) => {
      if (mine !== run.current) return
      setState((prev) => {
        switch (event.type) {
          case 'stage':
            return { ...prev, stage: event.code }
          case 'progress':
            return { ...prev, progress: { done: event.done, total: event.total } }
          case 'logs': {
            const partial = event.lines.filter((line) => line.code === 'ai.partial').at(-1)?.params?.text
            return typeof partial === 'string' ? { ...prev, partial } : prev
          }
          case 'finished':
            taskId.current = null
            return { ...prev, status: event.status, result: event.status === 'succeeded' ? (event.result as AiOutput) : null, error: event.error }
          default:
            return prev
        }
      })
    }
    try {
      const id = await startTask(AI_WRITER_ID, 'generate', { ...request, markdown: true }, onEvent)
      if (mine === run.current) taskId.current = id
      else void cancelTask(id)
    } catch (error) {
      if (mine === run.current) setState({ ...IDLE, status: 'failed', error: toAppError(error) })
    }
  }, [])

  const cancel = useCallback(() => {
    if (taskId.current) void cancelTask(taskId.current)
  }, [])

  return { ...state, running: state.status === 'running', start, cancel }
}
