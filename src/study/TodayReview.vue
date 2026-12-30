<script setup lang="ts">
import { ref, watch } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { NotebookPen, X } from '@lucide/vue'
import type { StudyCard } from '../memory/schedule'
import { localDate } from './calendar'

type Item = Pick<StudyCard, 'memory' | 'revision'> & {
  id: string
  day: string
  dueDay: string
  subject: string
  topic: string
  note: string
}
const props = defineProps<{ today: string }>()
const dialog = ref<HTMLDialogElement>()
const items = ref<Item[]>([])
const ready = ref(false)
const busy = ref(false)
const message = ref('')
const error = ref('')
const ratings = ['忘记', '困难', '良好', '简单'] as const
const refresh = ref(0)
watch(
  () => [props.today, refresh.value],
  async (_, __, cleanup) => {
    let active = true
    let timer: number | undefined
    cleanup(() => {
      active = false
      window.clearTimeout(timer)
    })
    try {
      const result = await invoke<{ items: Item[]; next: number | null }>(
        'study',
        { request: { kind: 'due' } },
      )
      if (!active) return
      items.value = result.items
      ready.value = true
      error.value = ''
      if (result.next !== null)
        timer = window.setTimeout(
          () => refresh.value++,
          Math.min(2147483647, Math.max(100, result.next - Date.now() + 50)),
        )
    } catch (e) {
      if (active) error.value = String(e)
    }
  },
  { immediate: true },
)

async function rate(item: Item, rating: 1 | 2 | 3 | 4) {
  if (busy.value) return
  busy.value = true
  message.value = ''
  try {
    const { schedule } = await import('../memory/schedule')
    const grade = schedule(item, rating, 0.9)
    const due = await invoke<number>('study', {
      request: { kind: 'review', grade },
    })
    items.value = items.value.filter((i) => i.id !== item.id)
    message.value = '下次复习 · ' + localDate(due)
    refresh.value++
  } catch (e) {
    error.value = String(e)
  } finally {
    busy.value = false
  }
}
function open() {
  message.value = ''
  refresh.value++
  dialog.value?.showModal()
}
</script>
<template>
  <button @click="open">
    <NotebookPen />今日复习<strong>{{
      ready ? items.length + ' 条' : '—'
    }}</strong>
  </button>

  <button v-if="items.length" class="preview" @click="open">
    <span>{{ items[0].topic }}</span>
    <small>{{ items[0].subject }} · {{ items[0].day }}</small>
  </button>
  <dialog ref="dialog" aria-label="今日复习">
    <div class="heading">
      <b>今日复习</b
      ><button aria-label="关闭" @click="dialog?.close()"><X /></button>
    </div>
    <p v-if="error" role="alert">
      {{ error }} <button @click="refresh++">重试</button>
    </p>
    <p v-if="message" role="status">{{ message }}</p>
    <p v-else-if="ready && !items.length && !error">暂时没有到期的学习记录。</p>
    <details v-for="item in items" :key="item.id">
      <summary>
        {{ item.topic }}
        <small
          >{{ item.subject }} · 学于 {{ item.day }}
          {{ item.dueDay < today ? ' · 已逾期' : '' }}</small
        >
      </summary>
      <p v-if="item.note">{{ item.note }}</p>
      <div class="ratings">
        <button
          v-for="n in [1, 2, 3, 4] as const"
          :key="n"
          :disabled="busy"
          @click="rate(item, n)"
        >
          {{ ratings[n - 1] }}
        </button>
      </div>
    </details>
  </dialog>
</template>
<style scoped>
.summary .preview {
  display: grid;
  min-width: 0;
  grid-template-columns: minmax(0, 1fr);
  text-align: left;
  gap: 2px;
  margin-top: -9px;
}
.preview > * {
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  margin: 0;
}
dialog {
  width: min(480px, 85vw);
  max-height: 72vh;
  padding: 20px 26px;
  background: var(--paper, #faf9f3);
  color: var(--ink);
  border: 1px solid var(--border);
  border-radius: 18px;
  overflow-wrap: anywhere;
}
dialog::backdrop {
  background: #15251e38;
}
.heading,
.ratings {
  display: flex;
  align-items: center;
  justify-content: space-between;
}
.heading {
  margin-bottom: 12px;
}
details {
  border-top: 1px solid var(--border);
  padding: 14px 0;
}
summary {
  cursor: pointer;
  line-height: 1.7;
}
small {
  display: block;
  margin-left: 18px;
  opacity: 0.75;
}
p {
  margin-top: 10px;
  white-space: pre-wrap;
  line-height: 1.7;
  font-size: 14px;
}
.ratings {
  gap: 8px;
  margin-top: 14px;
}
dialog .ratings button {
  justify-content: center;
  flex: 1;
  padding: 8px;
  background: var(--mist, #edf2eb);
  border-radius: 8px;
}
.ratings button:hover {
  outline: 1px solid currentColor;
}
</style>
