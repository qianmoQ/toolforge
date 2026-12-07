import { useCallback, useEffect, useRef, useState } from 'react'
import { cancelTask, startTask, toAppError, type AppError, type TaskEvent } from '@toolforge/plugin-ui-sdk'

export const AI_WRITER_ID = 'org.devlive.toolforge.ai-writer'

export type Action = 'polish' | 'proofread' | 'rewrite' | 'shorten' | 'expand' | 'summarize' | 'translate' | 'custom'

export const ACTIONS: Action[] = ['polish', 'proofread', 'rewrite', 'shorten', 'expand', 'summarize', 'translate', 'custom']

/** 翻译目标语言：值直接交给模型，显示名走翻译 */
export const LANGUAGES = ['Simplified Chinese', 'Traditional Chinese', 'English', 'Japanese', 'Korean', 'French', 'German', 'Spanish', 'Russian'] as const

export type Style = 'formal' | 'concise' | 'casual'
export type SummaryMode = 'paragraph' | 'points' | 'oneLine'

export const STYLES: Style[] = ['formal', 'concise', 'casual']
export const SUMMARY_MODES: SummaryMode[] = ['paragraph', 'points', 'oneLine']

export interface GenerateRequest {
  action: Action
  text: string
  language?: string
  instruction?: string
  markdown?: boolean
  style?: Style
  summary?: SummaryMode
  model?: string
}

export type Preset = 'acrostic' | 'couplet' | 'blessing' | 'custom'
export type Occasion =
  | 'springFestival'
  | 'newYear'
  | 'lanternFestival'
  | 'dragonBoat'
  | 'midAutumn'
  | 'birthday'
  | 'wedding'
  | 'teachersDay'
  | 'graduation'
  | 'housewarming'
  | 'businessOpening'

/** 内置预设；custom 是用户自定义的预设 */
export const PRESETS: Preset[] = ['acrostic', 'couplet', 'blessing']
export const OCCASIONS: Occasion[] = [
  'springFestival',
  'newYear',
  'lanternFestival',
  'dragonBoat',
  'midAutumn',
  'birthday',
  'wedding',
  'teachersDay',
  'graduation',
  'housewarming',
  'businessOpening',
]

export interface CreateRequest {
  preset: Preset
  text: string
  lineLength?: 5 | 7
  occasion?: Occasion
  instruction?: string
  model?: string
}

/** 创意写作结果的格式检查提示 */
export interface Check {
  code: string
  params: Record<string, unknown>
}

export interface GenerateOutput {
  text: string
  checks?: Check[]
  model: string
  promptTokens: number
  tokens: number
  elapsedMs: number
  truncated: boolean
}

export interface GenerationState {
  status: 'idle' | 'running' | 'succeeded' | 'failed' | 'cancelled'
  stage: string | null
  progress: { done: number; total: number } | null
  /** 生成中的文本（每隔一小段时间更新） */
  partial: string
  result: GenerateOutput | null
  error: AppError | null
}

const IDLE: GenerationState = { status: 'idle', stage: null, progress: null, partial: '', result: null, error: null }

/** 以任务方式运行 AI 写作助手的 generate，并读取流式输出 */
export function useGeneration() {
  const [state, setState] = useState<GenerationState>(IDLE)
  const taskId = useRef<string | null>(null)
  const run = useRef(0)

  useEffect(
    () => () => {
      run.current++
    },
    [],
  )

  const start = useCallback(async (request: GenerateRequest | CreateRequest, fn: 'generate' | 'create' = 'generate') => {
    const mine = ++run.current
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
            return {
              ...prev,
              status: event.status,
              result: event.status === 'succeeded' ? (event.result as GenerateOutput) : null,
              error: event.error,
            }
          default:
            return prev
        }
      })
    }
    try {
      taskId.current = await startTask(AI_WRITER_ID, fn, request, onEvent)
    } catch (error) {
      if (mine === run.current) setState({ ...IDLE, status: 'failed', error: toAppError(error) })
    }
  }, [])

  const cancel = useCallback(() => {
    if (taskId.current) void cancelTask(taskId.current)
  }, [])

  const reset = useCallback(() => {
    run.current++
    setState(IDLE)
  }, [])

  return { ...state, running: state.status === 'running', start, cancel, reset }
}
