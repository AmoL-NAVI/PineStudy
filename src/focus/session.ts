import { computed, ref, onMounted, onUnmounted } from 'vue'
import { register, skipped } from '../scene/registry'
import type { Scene } from '../scene/renderer'
import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
export type Mode = 'free' | 'pomodoro' | 'break'
export interface Settings {
  subject: string
  mode: Mode
  sleep: boolean
  scene: string
  animate: boolean
  show: boolean
  summary: boolean
  pinned: boolean
  locked: boolean
  zoom: number
  retention: number
}
export interface Summary {
  date: string
  today: number
  week: number
  month: number
  sessions: number
  subjects: Record<string, number>
  days: Record<string, number>
}
export interface State {
  desk: {
    current: null | {
      id: number
      elapsed: number
      running: boolean
      mode: Mode
      subject: string
    }
    revision: number
    subjects: string[]
    archived_subjects: string[]
    settings: Settings
    recovered: boolean
  }
  card: { revision: number; due: number }
  pending: number
  summary: Summary
  page?: number
  now: number
}
export function duration(ms: number) {
  const s = Math.floor(ms / 1000),
    m = Math.floor(s / 60),
    h = Math.floor(m / 60)
  return [...(h ? [h] : []), m % 60, s % 60]
    .map((x) => String(x).padStart(2, '0'))
    .join(':')
}
export function span(ms: number) {
  const m = Math.floor(ms / 60000)
  if (ms > 0 && m === 0) return Math.max(1, Math.floor(ms / 1000)) + ' 秒'
  return (m >= 60 ? Math.floor(m / 60) + ' 时 ' : '') + (m % 60) + ' 分'
}
export function useSession() {
  const state = ref<State>(),
    busy = ref(false),
    error = ref(''),
    visible = ref(false),
    documentVisible = ref(!document.hidden)
  let visibilityChanges = 0
  const desk = computed(() => state.value!.desk),
    prefs = computed(() => desk.value.settings)
  const current = computed(() => desk.value.current)
  const due = computed(() => state.value!.pending)
  const timer = computed(() => {
    const ms = current.value?.elapsed ?? 0
    const limit = { free: 0, pomodoro: 1500000, break: 300000 }[
      prefs.value.mode
    ]
    return duration(
      limit ? Math.ceil(Math.max(0, limit - ms) / 1000) * 1000 : ms,
    )
  })
  const stops: UnlistenFn[] = []
  function accept(v: State) {
    if (
      state.value &&
      (v.desk.revision < desk.value.revision ||
        v.card.revision < state.value.card.revision)
    )
      return
    if (
      state.value?.desk.current &&
      v.desk.current &&
      v.desk.current.id === current.value?.id &&
      v.desk.revision === desk.value.revision
    )
      v.desk.current.elapsed = Math.max(
        current.value.elapsed,
        v.desk.current.elapsed,
      )
    state.value = v
  }
  async function refresh() {
    const observed = visibilityChanges
    const data = await invoke<
      State & { visible: boolean; catalog: Scene[]; skipped: number }
    >('read_state')
    data.catalog.forEach(register)
    skipped.value = Math.max(data.skipped, skipped.value)
    accept(data)
    if (observed === visibilityChanges) visible.value = data.visible
  }
  function changed() {
    documentVisible.value = !document.hidden
    if (!document.hidden) void refresh().catch((e) => (error.value = String(e)))
  }
  onMounted(async () => {
    try {
      stops.push(
        await listen<Scene>('study-scene', (e) => register(e.payload)),
        await listen<State>('study-state', (e) => accept(e.payload)),
        await listen<[number, number, number]>(
          'study-time',
          ({ payload: [rev, elapsed] }) => {
            if (
              state.value &&
              desk.value.revision === rev &&
              current.value?.running
            ) {
              current.value.elapsed = Math.max(current.value.elapsed, elapsed)
            }
          },
          { target: location.hash === '#mini' ? 'mini' : 'main' },
        ),
        await listen<boolean>(
          'study-visible',
          (e) => {
            visibilityChanges++
            visible.value = e.payload
          },
          { target: location.hash === '#mini' ? 'mini' : 'main' },
        ),
        await listen<string>('study-error', (e) => {
          error.value = e.payload
        }),
      )
      document.addEventListener('visibilitychange', changed)
      await refresh()
    } catch (e) {
      error.value = String(e)
    }
  })
  onUnmounted(() => {
    stops.forEach((fn) => fn())
    document.removeEventListener('visibilitychange', changed)
  })
  async function perform<T>(fn: () => Promise<T>) {
    if (busy.value) return
    busy.value = true
    error.value = ''
    try {
      return await fn()
    } catch (e) {
      error.value = String(e)
      await refresh().catch(() => {})
    } finally {
      busy.value = false
    }
  }
  const desktop = (action: string) =>
    invoke<void>('desktop_action', { action }).catch((e) => {
      error.value = String(e)
    })
  const send = (action: object) =>
    invoke<void>('focus_action', { action, revision: desk.value.revision })
  const change = (patch: Partial<Settings>) =>
    perform(async () => {
      await send({ kind: 'set', settings: { ...prefs.value, ...patch } })
      if ('pinned' in patch || 'zoom' in patch) await desktop('adjust')
    })
  const act = (kind: string) => perform(() => send({ kind }))
  const toggle = () =>
    act(!current.value ? 'start' : current.value.running ? 'pause' : 'resume')
  return {
    state,
    desk,
    prefs,
    current,
    due,
    timer,
    busy,
    error,
    render: computed(() => visible.value && documentVisible.value),
    act,
    editSubject: (name: string, from?: string) =>
      perform(async () => {
        await send(
          from === undefined
            ? { kind: 'addsubject', name }
            : { kind: 'renamesubject', from, name },
        )
        return true
      }),
    archiveSubject: (name: string) =>
      perform(async () => {
        await send({ kind: 'archivesubject', name })
        return true
      }),
    restoreSubject: (name: string) =>
      perform(async () => {
        await send({ kind: 'restoresubject', name })
        return true
      }),
    toggle,
    change,
    desktop,
    refresh,
    backup: () => perform(() => invoke<string>('backup')),
  }
}
export type Session = ReturnType<typeof useSession>
