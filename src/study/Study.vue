<script setup lang="ts">
import { ref, computed, nextTick, onMounted } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import {
  Plus,
  ArrowUp,
  ArrowDown,
  Pencil,
  Trash2,
  ChevronLeft,
  ChevronRight,
  NotebookPen,
  CalendarDays,
  ListChecks,
} from '@lucide/vue'
import type { Session } from '../focus/session'
import { localDate } from './calendar'
import { grid, shift, percent } from './calendar'
type Plan = {
  id?: number
  name: string
  subject: string
  unit: string
  target: number
  progress: number
  finish: string | null
}
type Entry = {
  dueMs?: number | null
  firstDay?: string
  id?: string
  subject: string
  topic: string
  note: string
  day: string
}
type Data = { entries: Entry[]; plans: Plan[] }
const props = defineProps<{ session: Session; calendar: boolean }>()
const calendar = ref(props.calendar)
const today = computed(() => props.session.state.value!.summary.date)
const selected = ref(today.value)
const data = ref<Data>({ entries: [], plans: [] })
const busy = ref(false),
  error = ref(''),
  ready = ref(false)
const cells = computed(() => grid(selected.value))
const entries = computed(() =>
  data.value.entries.filter((e) => e.day === selected.value),
)
const counts = computed(() => {
  const days = new Map<string, number>()
  for (const e of data.value.entries)
    days.set(e.day, (days.get(e.day) ?? 0) + 1)
  return days
})
const dialog = ref<HTMLDialogElement>()
const plan = ref<Plan>(),
  entry = ref<Entry>()
const removing = ref(false)
const units = ['章', '页', '题', '小时']
const unit = ref('')
async function edit(item?: Plan | Entry, remove = false) {
  error.value = ''
  removing.value = remove
  if (calendar.value) {
    entry.value = item
      ? { ...(item as Entry) }
      : { day: selected.value, subject: '', topic: '', note: '' }
    plan.value = undefined
  } else {
    plan.value = item
      ? { ...(item as Plan) }
      : {
          name: '',
          subject: '',
          unit: '章',
          target: 10,
          progress: 0,
          finish: null,
        }
    unit.value = units.includes(plan.value.unit) ? plan.value.unit : ''
    entry.value = undefined
  }
  await nextTick()
  dialog.value?.showModal()
}
async function load(day: string, change?: object) {
  if (busy.value) return
  busy.value = true
  error.value = ''
  try {
    const result = await invoke<Data>('study', {
      request: { kind: 'month', day, change },
    })
    data.value = result
    selected.value = day
    ready.value = true
    dialog.value?.close()
  } catch (e) {
    error.value = String(e)
  } finally {
    busy.value = false
  }
}
function save() {
  const p = plan.value,
    e = entry.value
  if (removing.value)
    return load(
      selected.value,
      p ? { kind: 'removePlan', id: p.id } : { kind: 'removeEntry', id: e!.id },
    )
  if (p)
    return load(selected.value, {
      ...p,
      kind: 'plan',
      unit: unit.value || p.unit,
      finish: p.finish || null,
    })
  if (e)
    return load(e.day, {
      kind: 'entry',
      id: e.id,
      day: e.day,
      topic: e.topic,
      subject: e.subject,
      note: e.note,
    })
}
function add(p: Plan) {
  return load(selected.value, {
    ...p,
    kind: 'plan',
    progress: Number((p.progress + 1).toFixed(2)),
  })
}
onMounted(() => load(selected.value))
</script>
<template>
  <main class="page study">
    <h1>学习记录</h1>
    <div class="row toolbar">
      <div class="tabs">
        <button
          data-plans
          :class="{ active: !calendar }"
          @click="calendar = false"
        >
          <ListChecks />学习计划
        </button>
        <button
          data-calendar
          :class="{ active: calendar }"
          @click="calendar = true"
        >
          <CalendarDays />学习日历
        </button>
      </div>
      <button
        class="primary"
        data-new
        :disabled="busy || !ready"
        @click="edit()"
      >
        <Plus />{{ calendar ? '添加记录' : '新建计划' }}
      </button>
    </div>
    <div class="warn" v-if="error && !dialog?.open">
      {{ error }} <button @click="load(selected)">重试读取</button>
    </div>
    <template v-if="ready">
      <template v-if="!calendar">
        <div v-if="!data.plans.length" class="empty panel">
          <NotebookPen /><b>从一个学习目标开始</b
          >比如读完一本书，随时记下已读的页数。
        </div>
        <article v-for="(p, i) in data.plans" :key="p.id" class="panel plan">
          <div class="row">
            <div class="name">
              <span class="tag">{{ p.subject }}</span
              ><b>{{ p.name }}</b>
            </div>
            <div class="tools">
              <button
                title="上移"
                :disabled="busy || !i"
                @click="load(selected, { kind: 'move', id: p.id, up: true })"
              >
                <ArrowUp />
              </button>
              <button
                title="下移"
                :disabled="busy || i === data.plans.length - 1"
                @click="load(selected, { kind: 'move', id: p.id, up: false })"
              >
                <ArrowDown />
              </button>
              <button title="编辑计划与进度" :disabled="busy" @click="edit(p)">
                <Pencil />
              </button>
              <button title="删除计划" :disabled="busy" @click="edit(p, true)">
                <Trash2 />
              </button>
            </div>
          </div>
          <div class="row metrics">
            <span
              ><b>{{ p.progress }}</b> / {{ p.target }} {{ p.unit }}</span
            >
            <small v-if="p.finish">{{ p.finish }} 完成</small>
            <strong :title="p.target ? '' : '目标为零，暂不计算比例'">{{
              percent(p.progress, p.target)
            }}</strong>
            <button
              class="increment"
              title="增加一个单位"
              :disabled="busy || p.progress > 999999999"
              @click="add(p)"
            >
              ＋1
            </button>
          </div>
          <div class="track">
            <div
              :style="{
                width:
                  (p.target
                    ? Math.min(100, (p.progress / p.target) * 100)
                    : 0) + '%',
              }"
            />
          </div>
        </article>
      </template>
      <div v-else class="spread">
        <section class="panel month">
          <div class="row">
            <b
              >{{ selected.slice(0, 4) }} 年
              {{ Number(selected.slice(5, 7)) }} 月</b
            >
            <div class="tools">
              <button
                title="上个月"
                :disabled="busy || selected.startsWith('0001-01')"
                @click="load(shift(selected, -1))"
              >
                <ChevronLeft />
              </button>
              <button class="today" :disabled="busy" @click="load(today)">
                今天
              </button>
              <button
                title="下个月"
                :disabled="busy || selected.startsWith('9999-12')"
                @click="load(shift(selected, 1))"
              >
                <ChevronRight />
              </button>
            </div>
          </div>
          <div class="grid">
            <small v-for="w in '一二三四五六日'" :key="w">{{ w }}</small>
            <button
              v-for="(d, i) in cells.days"
              :key="d"
              :style="i === 0 ? { gridColumnStart: cells.offset + 1 } : {}"
              :data-day="d"
              :aria-label="d + '，' + (counts.get(d) || 0) + ' 条记录'"
              :aria-pressed="selected === d"
              :class="{
                marked: counts.has(d),
                current: d === today,
                chosen: selected === d,
              }"
              :disabled="busy"
              @click="selected = d"
            >
              {{ i + 1 }}
            </button>
          </div>
        </section>
        <section class="journal">
          <div class="row">
            <b
              >{{ Number(selected.slice(5, 7)) }} 月
              {{ Number(selected.slice(8)) }} 日</b
            ><small>{{ entries.length }} 条记录</small>
          </div>
          <p v-if="!entries.length" class="caption">这一天还没有记录。</p>
          <article v-for="e in entries" :key="e.id">
            <div class="row">
              <span class="tag">{{ e.subject }}</span>
              <div class="tools">
                <button title="编辑记录" :disabled="busy" @click="edit(e)">
                  <Pencil /></button
                ><button
                  title="删除记录"
                  :disabled="busy"
                  @click="edit(e, true)"
                >
                  <Trash2 />
                </button>
              </div>
            </div>
            <b>{{ e.topic }}</b>
            <small v-if="e.dueMs || e.firstDay"
              >下次复习 · {{ e.dueMs ? localDate(e.dueMs) : e.firstDay }}</small
            >
            <p v-if="e.note">{{ e.note }}</p>
          </article>
        </section>
      </div>
    </template>
    <dialog
      ref="dialog"
      @cancel="busy && $event.preventDefault()"
      @close="error = ''"
    >
      <form @submit.prevent="save">
        <h2>
          {{
            removing
              ? '删除'
              : plan?.id || entry?.id
                ? '编辑'
                : plan
                  ? '新建'
                  : '添加'
          }}{{ plan ? '学习计划' : '学习记录' }}
        </h2>
        <p v-if="removing">
          确定删除「{{ plan?.name || entry?.topic }}」吗？删除后无法撤销。
        </p>
        <template v-else-if="plan">
          <label
            >计划名称<input
              autofocus
              required
              maxlength="80"
              name="name"
              v-model.trim="plan.name"
              placeholder="例如，精读《乡土中国》"
          /></label>
          <div class="pair">
            <label
              >学科<input
                required
                maxlength="32"
                name="subject"
                v-model.trim="plan.subject"
            /></label>
            <label
              >计量单位<select
                v-model="unit"
                @change="!unit && (plan.unit = '')"
              >
                <option v-for="u in units" :key="u">{{ u }}</option>
                <option value="">自定义</option>
              </select></label
            >
            <label
              >目标数量<input
                name="target"
                required
                type="number"
                min="0"
                max="1000000000"
                step="0.01"
                v-model="plan.target"
            /></label>
            <label
              >当前进度<input
                name="progress"
                required
                type="number"
                min="0"
                max="1000000000"
                step="0.01"
                v-model="plan.progress"
            /></label>
          </div>
          <label v-if="!unit"
            >自定义单位<input required maxlength="12" v-model.trim="plan.unit"
          /></label>
          <label
            >完成日期（可选）<input
              type="date"
              min="0001-01-01"
              max="9999-12-31"
              v-model="plan.finish"
          /></label>
        </template>
        <template v-else-if="entry">
          <label
            >知识点名称<input
              autofocus
              required
              name="topic"
              maxlength="120"
              v-model.trim="entry.topic"
          /></label>
          <div class="pair">
            <label
              >学科<input
                required
                name="subject"
                maxlength="32"
                v-model.trim="entry.subject"
            /></label>
            <label
              >学习日期<input
                required
                name="day"
                type="date"
                min="0001-01-01"
                max="9999-12-31"
                v-model="entry.day"
            /></label>
          </div>
          <label
            >备注（可选）<textarea
              name="note"
              rows="4"
              maxlength="2000"
              v-model="entry.note"
            />
          </label>
        </template>
        <p v-if="error" class="warn">{{ error }}</p>
        <div class="actions">
          <button
            type="button"
            class="secondary"
            :disabled="busy"
            @click="dialog?.close()"
          >
            取消
          </button>
          <button
            type="submit"
            class="primary"
            :class="{ danger: removing }"
            :disabled="busy"
          >
            {{ removing ? '确认删除' : '保存' }}
          </button>
        </div>
      </form>
    </dialog>
  </main>
</template>
<style scoped>
.study {
  width: min(94%, 860px);
  overflow-wrap: anywhere;
}
h1 {
  margin-bottom: 20px;
}
.row,
.tabs,
.tools,
.name,
.actions {
  display: flex;
  align-items: center;
}
.row {
  justify-content: space-between;
  gap: 10px;
}
.toolbar {
  margin-bottom: 24px;
}
.tabs {
  background: #4467480c;
  border-radius: 14px;
  padding: 4px;
}
.tabs button {
  padding: 9px 16px;
  border-radius: 11px;
  color: #65766a;
}
.tabs .active {
  background: #fffef9;
  color: var(--accent);
  box-shadow: 0 1px 6px #20382212;
  font-weight: 600;
}
.panel,
dialog {
  border: 1px solid var(--border);
  border-radius: 20px;
  background: #fffefaac;
  padding: 21px 25px;
}
.empty {
  display: grid;
  justify-items: center;
  gap: 12px;
  padding: 65px;
  color: var(--muted);
}
.empty svg {
  width: 32px;
  height: 32px;
}
b {
  font-size: 16px;
  color: var(--ink);
}
.plan {
  margin: 14px 0;
}
.name {
  gap: 12px;
  flex-wrap: wrap;
}
.tag,
.increment,
.today {
  border-radius: 9px;
  background: #e6eee5;
  color: var(--accent);
  padding: 4px 10px;
  font-size: 13px;
}
.tools {
  flex: none;
}
.tools button {
  width: 32px;
  height: 32px;
  border-radius: 9px;
  color: #62766b;
}
.tools .today {
  width: auto;
}
.tools svg {
  width: 16px;
  height: 16px;
}
.metrics {
  justify-content: start;
  color: #64766c;
  margin: 12px 0 9px;
  font-variant-numeric: tabular-nums;
  flex-wrap: wrap;
}
small {
  color: var(--muted);
  font-size: 13px;
}
strong {
  margin-left: auto;
  color: var(--accent);
}
.increment {
  font-weight: 600;
  min-width: 46px;
}
.track,
.track div {
  border-radius: 6px;
  background: #e5ebe4;
  height: 9px;
}
.track div {
  background: linear-gradient(90deg, #84aa8d, #538265);
  transition: width 0.25s;
}
.spread {
  display: grid;
  grid-template-columns: 1.45fr 1fr;
  gap: 4%;
  align-items: start;
}
.month {
  padding: 20px;
}
.grid {
  display: grid;
  grid-template-columns: repeat(7, 1fr);
  justify-items: center;
  gap: 6px 0;
  margin-top: 22px;
}
.grid small {
  margin-bottom: 7px;
}
.grid button {
  border-radius: 50%;
  width: min(100%, 42px);
  aspect-ratio: 1;
  position: relative;
  font-size: 15px;
}
.current {
  box-shadow: inset 0 0 0 1px var(--accent);
}
.grid .chosen,
.grid .chosen:hover {
  background: var(--accent);
  color: white;
}
.marked:after {
  content: '';
  position: absolute;
  bottom: 9%;
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: currentColor;
}
.journal {
  padding-top: 20px;
}
.journal > .row {
  height: 32px;
  margin-bottom: 12px;
}
.journal article {
  border-top: 1px solid var(--border);
  padding: 15px 0;
  user-select: text;
}
.journal article b {
  display: block;
  margin: 8px 0;
}
.journal p {
  white-space: pre-wrap;
  color: #65766a;
}
dialog {
  background: var(--paper);
  color: inherit;
  width: 455px;
  padding: 26px;
  box-shadow: 0 25px 70px #233e3426;
}
dialog::backdrop {
  background: #19382938;
}
form,
.pair,
label {
  display: grid;
  gap: 15px;
  min-width: 0;
}
.pair {
  grid-template-columns: repeat(2, minmax(0, 1fr));
}
label {
  gap: 5px;
  font-size: 13px;
}
input,
select,
textarea {
  min-width: 0;
  width: 100%;
  border-radius: 9px;
  border: 1px solid #405e4733;
  background: #ffffffb0;
  padding: 9px 10px;
  font: inherit;
  font-size: 14px;
  color: inherit;
  outline-color: var(--accent);
}
input,
textarea {
  cursor: text;
}
textarea {
  resize: vertical;
}
.actions {
  justify-content: flex-end;
  gap: 12px;
  margin-top: 6px;
}
.warn {
  color: #984834;
}
.primary.danger {
  background: #984834;
}
</style>
