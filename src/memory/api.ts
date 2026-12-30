import { invoke } from '@tauri-apps/api/core'
import type { StudyCard } from './schedule'
import type { NativeCard } from './native'
export type Deck = {
  id: number
  name: string
  parent: number | null
  path: string
  depth: number
  limit: number | null
  hidden: boolean
  archived: boolean
  total: number
  fresh: number
  due: number
  learning: number
  done: number
  started: number
  repair: number
  suspended: number
  next: number | null
}
export type Item = StudyCard & {
  native: NativeCard
  images: Record<string, string>
  issue: string
}
export type Board = {
  undo: number | null
  decks: Deck[]
  remaining: number
  card: Item | null
  now: number
}
export type Report = {
  plan: string
  types: Record<string, number>
  reasons: Record<string, number>
  references: number
  samples: {
    guid: string
    ordinal: number
    kind: string
    trace: string
    issue: string
    key: string
    question: string
  }[]
  sha256: string
  file: string
  format: string
  paths: string[]
  cards: number
  notes: number
  media: number
  models: number
  scripted: number
  history: number
  repair: number
  missing: number
  unsupported: number
  existing: number
  conflicts: number
  examples: string[]
  added: number
  first?: number
}
export const library = <T>(kind: string, payload: object = {}) =>
  invoke<T>('library', { request: { kind, ...payload } })
export const when = (ms: number) =>
  new Date(ms).toLocaleString('zh-CN', {
    month: 'short',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
  })
export const interval = (ms: number) =>
  ms >= 86400000
    ? Math.round(ms / 86400000) + ' 天'
    : ms >= 3600000
      ? +(ms / 3600000).toFixed(1) + ' 小时'
      : Math.round(ms / 60000) + ' 分钟'
