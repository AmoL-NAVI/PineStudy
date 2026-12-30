<script setup lang="ts">
import { ref, computed, onMounted, onUnmounted, nextTick, watch } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import {
  ArrowLeft,
  ChevronRight,
  FileDown,
  Layers,
  Search,
  Check,
} from '@lucide/vue'
import type { Session } from '../focus/session'
import { schedule } from './schedule'
import Cards from './Cards.vue'
import Face from './Face.vue'
import { labels } from './native'
import {
  library,
  interval,
  when,
  type Board,
  type Report,
  type Deck,
} from './api'
import './memory.css'
const props = defineProps<{ session: Session }>()
const { prefs } = props.session
const board = ref<Board>(),
  deck = ref(0),
  study = ref(false),
  busy = ref(false),
  message = ref(''),
  error = ref('')
const report = ref<Report | null>(null),
  search = ref(''),
  answer = ref(false),
  skip = ref<number[]>([])
const reading = ref<HTMLElement>(),
  solution = ref<HTMLElement>()
const card = computed(() => board.value?.card)
const current = computed(() =>
  board.value?.decks.find((d) => d.id === deck.value),
)
const shown = computed(() =>
  board.value?.decks.filter(
    (d) =>
      !d.hidden &&
      d.path.toLowerCase().includes(search.value.trim().toLowerCase()),
  ),
)
const ratings = ['重来', '困难', '良好', '简单'],
  meaning = ['没想起或答错', '想起了，但很吃力', '正确回忆', '轻松想起']
const at = ref(new Date())
const grades = computed(() =>
  card.value && answer.value
    ? ([1, 2, 3, 4] as const).map((n) =>
        schedule(card.value!, n, prefs.value.retention, at.value),
      )
    : [],
)
let timer: number
const panel = ref<'home' | 'cards' | 'deck' | 'settings' | 'stats' | 'export'>(
  'home',
)
const create = ref(false),
  trash = ref(false)
const editDeck = ref({
  id: 0,
  name: '',
  parent: null as number | null,
  limit: '' as string | number,
})
const active = computed(
  () => board.value?.decks.filter((d) => !d.hidden && d.id) || [],
)
const globalLimit = ref(20),
  retention = ref(90)
type Day = {
  day: string
  total: number
  fresh: number
  cards: number
  ratings: number[]
}
const days = ref<Day[]>([])
const totals = computed(() =>
  ratings.map((_, i) => days.value.reduce((n, d) => n + d.ratings[i], 0)),
)
const nativeExport = ref(true)
const exported = ref<{
  file: string
  cards: number
  media: number
  skipped: number
  reduced: number
}>()
function home(scope = deck.value) {
  panel.value = 'home'
  trash.value = false
  go(scope)
}
function manage(d?: Deck) {
  editDeck.value = {
    id: d?.id ?? 0,
    name: d?.name ?? '',
    parent: d ? d.parent : deck.value || null,
    limit: d?.limit ?? '',
  }
  panel.value = 'deck'
  error.value = ''
}
function decks(action: object, deleted = false) {
  run(async () => {
    const id = await library<number>('change', { action })
    search.value = ''
    panel.value = 'home'
    trash.value = false
    message.value = deleted ? '已移入回收站，子牌组和记录均保留' : '牌组已保存'
    await load(deleted ? 0 : id, false)
  })
}
function browse(add = false) {
  create.value = add
  panel.value = 'cards'
  message.value = ''
  error.value = ''
}
function settings() {
  globalLimit.value = board.value!.decks[0].limit ?? 20
  retention.value = Math.round(prefs.value.retention * 100)
  panel.value = 'settings'
}
function saveLimit() {
  run(async () => {
    await library('change', {
      action: { op: 'daily', limit: globalLimit.value },
    })
    await load()
    message.value = '每日上限已保存'
    panel.value = 'home'
  })
}
function stats() {
  run(async () => {
    days.value = await library('stats', { deck: deck.value })
    panel.value = 'stats'
  })
}
function formatExport(native: boolean) {
  nativeExport.value = native
  exported.value = undefined
}
function showExport() {
  formatExport(true)
  panel.value = 'export'
}
function doExport() {
  run(async () => {
    exported.value = await library('export', {
      deck: deck.value,
      native: nativeExport.value,
    })
  })
}
function undo() {
  const log = board.value?.undo
  if (!log) return
  run(async () => {
    const id = await library<number>('change', { action: { op: 'undo', log } })
    skip.value = skip.value.filter((x) => x !== id)
    message.value = '已撤销卡片 #' + id + ' 的评分'
    await load()
  })
}
function suspend() {
  if (!card.value) return
  run(async () => {
    await library('change', {
      action: {
        op: 'flag',
        flag: 'suspended',
        value: true,
        id: card.value!.id,
        revision: card.value!.revision,
      },
    })
    message.value = '已暂停，可在浏览卡片中恢复'
    await load()
  })
}
async function run(f: () => Promise<void>) {
  if (busy.value) return
  busy.value = true
  error.value = ''
  try {
    await f()
  } catch (e) {
    error.value = String(e)
  } finally {
    busy.value = false
  }
}
async function load(scope = deck.value, active = study.value) {
  const data = await library<Board>('queue', {
    deck: scope,
    study: active,
    skip: skip.value,
  })
  board.value = data
  deck.value = scope
  study.value = active
  answer.value = false
  await nextTick()
  reading.value?.scrollTo(0, 0)
}
function go(scope: number, active = false) {
  run(async () => {
    skip.value = []
    message.value = ''
    await load(scope, active)
  })
}
function inspect() {
  run(async () => {
    message.value = ''
    report.value = await library<Report | null>('inspect')
  })
}
function commit() {
  run(async () => {
    const r = await library<Report>('commit', {
      digest: report.value!.sha256,
      plan: report.value!.plan,
    })
    report.value = null
    search.value = ''
    message.value =
      '已导入 ' +
      r.added +
      ' 张 · 保留原卡 ' +
      (r.existing + r.conflicts) +
      ' 张 · 待修复 ' +
      r.repair +
      ' 张'
    await load(r.first ?? deck.value, false)
  })
}
function cancel() {
  run(async () => {
    await library('cancel')
    report.value = null
  })
}
function reveal() {
  if (busy.value || !card.value || answer.value) return
  at.value = new Date()
  answer.value = true
  nextTick(() => solution.value?.scrollIntoView({ block: 'nearest' }))
}
function grade(index: number) {
  if (!answer.value || !card.value || busy.value) return
  run(async () => {
    const g = schedule(
      card.value!,
      (index + 1) as 1 | 2 | 3 | 4,
      prefs.value.retention,
    )
    await invoke('review', { grade: g })
    answer.value = false
    message.value = ratings[index] + ' · 下次 ' + when(g.card.due.getTime())
    await load()
  })
}
function pass() {
  run(async () => {
    skip.value.push(card.value!.id)
    await load()
  })
}
function key(e: KeyboardEvent) {
  if (
    e.isComposing ||
    e.repeat ||
    busy.value ||
    e.altKey ||
    e.metaKey ||
    panel.value === 'cards'
  )
    return
  if (e.code === 'Escape' && report.value) {
    cancel()
    return
  }
  if (e.code === 'Escape' && panel.value !== 'home') {
    home()
    return
  }
  if (
    panel.value !== 'home' ||
    report.value ||
    /^(INPUT|TEXTAREA|SELECT)$/.test((e.target as HTMLElement)?.tagName)
  )
    return
  if (e.ctrlKey && e.key.toLowerCase() === 'z') {
    e.preventDefault()
    undo()
    return
  }
  if (e.ctrlKey) return
  if (!study.value) {
    if (e.key === 'b') browse()
    if (e.key === 'n') browse(true)
    if (e.key === 'r') go(deck.value, true)
    return
  }
  if (e.key === 's' && card.value) suspend()
  if (e.key === 'j' && card.value) pass()
  if (e.code === 'Escape') go(deck.value)
  else if (e.code === 'Space' && card.value) {
    e.preventDefault()
    reveal()
  } else if (/^[1-4]$/.test(e.key)) grade(Number(e.key) - 1)
}
watch(
  () => props.session.state.value?.summary.date,
  () => {
    if (panel.value === 'home' && !answer.value) go(deck.value, study.value)
  },
)
onMounted(() => {
  go(0)
  window.addEventListener('keydown', key)
})
watch(props.session.render,visible=>{
  clearInterval(timer)
  if(!visible) return
  timer = window.setInterval(() => {
    if (
      panel.value === 'home' &&
      !report.value &&
      !busy.value &&
      !card.value &&
      props.session.render.value &&
      !error.value
    )
      run(() => load())
  }, 30000)
},{immediate:true})
onUnmounted(() => {
  clearInterval(timer)
  window.removeEventListener('keydown', key)
  if (report.value) library('cancel').catch(() => {})
})
</script>
<template>
  <main class="memory">
    <div v-if="error" class="notice warn" role="alert">
      {{ error }} <button @click="error = ''">关闭</button>
    </div>
    <template v-if="study">
      <div class="row">
        <button class="quiet" @click="go(deck)"><ArrowLeft />返回</button>
        <span class="clip"
          >{{ current?.path || '全部牌组' }} · 剩余
          {{ board?.remaining }} 张</span
        >
        <div class="grow" />
        <button
          v-if="board?.undo"
          class="quiet"
          data-undo
          :disabled="busy"
          @click="undo"
          title="全库最近一次评分 · Ctrl+Z"
        >
          撤销评分
        </button>
        <button
          v-if="card"
          class="quiet"
          data-pause
          :disabled="busy"
          @click="suspend"
          title="S"
        >
          暂停
        </button>
        <button
          class="quiet"
          v-if="card"
          data-skip
          :disabled="busy"
          @click="pass"
        >
          跳过
        </button>
      </div>
      <div class="reading" ref="reading">
        <article v-if="card" :key="card.id" class="sheet" :data-card="card.id">
          <div class="caption">
            {{ labels[card.native.draft.kind] }} · {{ card.deck }}
          </div>
          <Face
            :blocks="card.native.front"
            :images="card.images"
            :answer="answer ? card.native.draft.key : undefined"
            interactive
          />
          <div v-if="answer" ref="solution" data-solution class="solution">
            <div class="eyebrow">参考答案 {{ card.native.draft.key }}</div>
            <Face :blocks="card.native.back" :images="card.images" />
          </div>
        </article>
        <div class="empty" v-else>
          <Check />
          <h2>当前队列已完成</h2>
          <p v-if="current?.next">下次到期　{{ when(current.next) }}</p>
          <p v-if="skip.length">本轮跳过 {{ skip.length }} 张</p>
          <button class="secondary" @click="go(deck, true)">
            重新检查队列
          </button>
        </div>
      </div>
      <div class="grading">
        <div v-if="answer" class="row grades">
          <button
            v-for="(g, i) in grades"
            :key="i"
            :data-grade="i + 1"
            :title="meaning[i]"
            :disabled="busy"
            :class="i === 2 ? 'primary' : 'secondary'"
            @click="grade(i)"
          >
            <span>{{ i + 1 }}　{{ ratings[i] }}</span
            ><small>{{ interval(g.card.due.getTime() - at.getTime()) }}</small>
          </button>
        </div>
        <button
          v-else-if="card"
          class="primary"
          data-reveal
          :disabled="busy"
          @click="reveal"
        >
          显示答案　<small>空格</small>
        </button>
        <p class="hint">
          {{
            answer
              ? '按 1–4 评分　·　答错请选重来，困难表示仍能想起'
              : message ||
                '空格翻面　·　J 跳过　·　S 暂停　·　Ctrl+Z 撤销　·　Esc 返回'
          }}
        </p>
      </div>
    </template>
    <Cards
      v-else-if="panel === 'cards' && board"
      :deck="deck"
      :decks="board.decks"
      :create="create"
      @back="home()"
      @changed="session.refresh()"
    />
    <template v-else-if="panel !== 'home' && board">
      <div class="row heading">
        <button class="quiet" @click="home()" data-home :disabled="busy">
          <ArrowLeft />返回
        </button>
        <h1>
          {{
            panel === 'deck'
              ? editDeck.id
                ? '编辑牌组'
                : '新建牌组'
              : panel === 'settings'
                ? '复习设置'
                : panel === 'stats'
                  ? '复习统计'
                  : '导出卡包'
          }}
        </h1>
        <div class="grow clip">{{ current?.path || '全部牌组' }}</div>
      </div>
      <div class="scroll form">
        <form
          v-if="panel === 'deck'"
          @submit.prevent="
            decks({
              op: 'deck',
              ...editDeck,
              limit: editDeck.limit === '' ? null : Number(editDeck.limit),
            })
          "
        >
          <label
            >牌组名称<input
              data-deck-name
              v-model.trim="editDeck.name"
              required
              maxlength="100"
          /></label>
          <label
            >上级牌组<select v-model="editDeck.parent">
              <option :value="null">顶层</option>
              <option
                v-for="d in active.filter((d) => d.id !== editDeck.id)"
                :value="d.id"
                :key="d.id"
              >
                {{ d.path }}
              </option>
            </select></label
          >
          <label
            >每日新卡上限 · 含子牌组<input
              type="number"
              min="0"
              max="9999"
              v-model="editDeck.limit"
              placeholder="留空沿用上级限制"
          /></label>
          <div class="row">
            <button class="primary" data-save-deck :disabled="busy">
              保存牌组
            </button>
            <div class="grow" />
            <button
              v-if="editDeck.id"
              type="button"
              class="quiet"
              data-archive
              :disabled="busy"
              @click="
                decks({ op: 'archive', id: editDeck.id, value: true }, true)
              "
            >
              将牌组和子牌组移入回收站
            </button>
          </div>
        </form>
        <template v-else-if="panel === 'settings'">
          <form @submit.prevent="saveLimit">
            <label
              >全库每日新卡上限<input
                data-limit
                v-model.number="globalLimit"
                required
                type="number"
                min="0"
                max="9999"
            /></label>
            <p>
              0
              表示只复习旧卡。牌组上限在编辑牌组中设置，父级与全库额度同时生效。同笔记的新卡每天最多引入一张。
            </p>
            <button class="secondary" data-save-limit :disabled="busy">
              保存每日上限
            </button>
          </form>
          <form
            @submit.prevent="session.change({ retention: retention / 100 })"
          >
            <label
              >目标记忆率　{{ retention }}%<input
                type="range"
                min="75"
                max="97"
                v-model.number="retention"
            /></label>
            <p>ts-fsrs 5.4.2 · FSRS-6.0　只影响后续评分，不改写历史。</p>
            <button
              class="secondary"
              :disabled="
                session.busy.value ||
                retention === Math.round(prefs.retention * 100)
              "
            >
              应用记忆率
            </button>
          </form>
        </template>
        <template v-else-if="panel === 'stats'">
          <div class="overview">
            <strong
              >近 30 天 ·
              {{ totals.reduce((a, b) => a + b, 0) }} 次有效评分</strong
            >
            <div class="metrics">
              <div v-for="(label, i) in ratings" :key="label">
                <b>{{ totals[i] }}</b
                >{{ label }}
              </div>
            </div>
          </div>
          <p class="hint">
            按评分时的牌组与本地日期统计。已撤销的评分不计，已练张数按日去重。
          </p>
          <table class="history">
            <thead>
              <tr>
                <th>日期</th>
                <th>已练</th>
                <th>新卡</th>
                <th>评分</th>
                <th v-for="r in ratings" :key="r">{{ r }}</th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="day in days" :key="day.day">
                <td>{{ day.day }}</td>
                <td>{{ day.cards }}</td>
                <td>{{ day.fresh }}</td>
                <td>{{ day.total }}</td>
                <td v-for="(n, i) in day.ratings" :key="i">{{ n }}</td>
              </tr>
            </tbody>
          </table>
          <p v-if="!days.length" class="empty">近 30 天没有复习记录</p>
        </template>
        <template v-else>
          <h3>导出所选牌组与子牌组</h3>
          <div class="row">
            <button
              class="secondary"
              data-native-export
              :aria-pressed="nativeExport"
              @click="formatExport(true)"
              :disabled="busy"
            >
              松灯原生 · .pinecards
            </button>
            <button
              class="secondary"
              data-basic-export
              :aria-pressed="!nativeExport"
              @click="formatExport(false)"
              :disabled="busy"
            >
              基础正反面 · APKG
            </button>
          </div>
          <p v-if="nativeExport">
            保留题型、稳定身份、原始字段与模型、来源、手动修改、标签、暂停、标记和待修复卡。完整导出一个来源时包含其全部原始媒体，子集仅带相关媒体。原文可能含私人内容，分享前请核对。
          </p>
          <p v-else>
            仅保留清洗后的正反面、GUID、牌组路径、标签与引用图片。省略其他字段、外观和脚本，跳过多模板、填空、待修复及不支持的卡面。
          </p>
          <p>
            含已暂停卡，不含回收站、排程和历史。保留学习记录请在设置中创建数据库备份。请确认有权导出。
          </p>
          <button
            class="primary"
            data-export-go
            :disabled="busy"
            @click="doExport"
          >
            {{ busy ? '正在导出…' : '导出到本机' }}
          </button>
          <div v-if="exported" data-exported class="notice">
            导出 {{ exported.cards }} 张 · {{ exported.media }} 个媒体 · 跳过
            {{ exported.skipped }} 张 · 简化多字段
            {{ exported.reduced }} 张<br />{{ exported.file }}
          </div>
        </template>
      </div>
    </template>
    <template v-else>
      <div class="row heading" :inert="busy">
        <h1>记忆中心</h1>
        <div class="grow" />
        <template v-if="!report && board">
          <button class="quiet" data-stats @click="stats">统计</button>
          <button class="quiet" data-settings @click="settings">
            复习设置
          </button>
          <button class="quiet" data-export @click="showExport">导出</button>
        </template>
        <button
          class="secondary"
          v-if="!report"
          :disabled="busy"
          data-import
          @click="inspect"
        >
          <FileDown />导入卡包
        </button>
      </div>
      <div v-if="report" class="scroll report">
        <h2>导入预览</h2>
        <p class="clip">{{ report.file }}</p>
        <p>
          {{ report.format }}　·　{{ report.paths.length }} 个有卡牌组　·　{{
            report.notes
          }}
          条笔记　·　{{ report.cards }} 张卡　·　{{ report.media }} 个媒体
        </p>
        <div class="notice">
          新增 {{ report.added }}　已存在 {{ report.existing }}　冲突
          {{ report.conflicts }}　待修复 {{ report.repair }}
        </div>
        <p>
          <span v-for="(count, kind) in report.types" :key="kind"
            >{{ kind }} {{ count }}　</span
          >
          · 引用图片 {{ report.references }} 份
        </p>
        <p>
          新卡使用本地 FSRS。已有身份和冲突均跳过，保留本地内容与进度。<span
            v-if="report.history"
            >忽略 {{ report.history }} 张外部学习状态。</span
          >
        </p>
        <div v-if="report.repair" class="notice">
          待修复卡保留原文，核对并保存后才进入复习。
          <div v-for="(n, reason) in report.reasons" :key="reason">
            {{ reason }} · {{ n }} 张
          </div>
        </div>
        <details data-samples>
          <summary>查看转换示例与判定依据</summary>
          <div
            v-for="item in report.samples"
            :key="item.guid + '_' + item.ordinal"
            class="sample-row"
          >
            <strong
              >{{ item.kind }} · {{ item.guid }} / {{ item.ordinal }}</strong
            >
            <p>
              {{ item.issue || item.trace }}
              <span v-if="item.key && !item.issue"> · 答案 {{ item.key }}</span>
            </p>
            <div class="hint">
              {{ item.question.replace(/<[^>]*>/g, ' ').trim() }}
            </div>
          </div>
        </details>
        <p v-if="report.scripted">
          含脚本的模型
          {{ report.scripted }} 个。仅显示安全字段，忽略原模板脚本、样式和外链。
        </p>
        <p v-if="report.missing || report.unsupported">
          缺失引用 {{ report.missing }} · 未支持媒体
          {{ report.unsupported }}，受影响卡片不进入队列。
        </p>
        <p v-if="report.conflicts">
          冲突 GUID 示例　{{ report.examples.join('、') }}
        </p>
        <details>
          <summary>查看牌组与文件摘要</summary>
          <p>SHA-256　{{ report.sha256 }}</p>
          <div v-for="p in report.paths" :key="p">{{ p }}</div>
        </details>
        <div class="row">
          <button class="primary" data-confirm :disabled="busy" @click="commit">
            确认导入</button
          ><button class="quiet" :disabled="busy" @click="cancel">取消</button>
        </div>
      </div>
      <template v-else-if="board && current">
        <div v-if="message" class="notice">{{ message }}</div>
        <div class="overview">
          <div class="row">
            <strong class="clip">{{ current.path || '全部牌组' }}</strong
            ><span class="hint">共 {{ current.total }} 张</span>
            <div class="grow" />
            <button
              class="primary"
              title="R 开始复习"
              :disabled="busy"
              data-start
              @click="go(deck, true)"
            >
              开始复习 · {{ board.remaining }} <ChevronRight />
            </button>
          </div>
          <div class="metrics">
            <div
              v-for="(v, k) in {
                已到期: current.due,
                新卡: current.fresh,
                学习中: current.learning,
                今日已练: current.done,
              }"
              :key="k"
            >
              <b>{{ v }}</b
              >{{ k }}
            </div>
          </div>
        </div>
        <div class="row actions" :inert="busy">
          <button class="secondary" data-browse @click="browse()" title="B">
            浏览卡片
          </button>
          <button class="quiet" data-add @click="browse(true)" title="N">
            ＋ 新增卡片
          </button>
          <button class="quiet" data-new-deck @click="manage()">
            ＋ 新建牌组
          </button>
          <button
            v-if="deck"
            class="quiet"
            data-manage
            @click="manage(current)"
          >
            编辑牌组
          </button>
          <div class="grow" />
          <button
            v-if="board.undo"
            data-undo
            class="quiet"
            title="全库最近一次评分 · Ctrl+Z"
            @click="undo"
          >
            撤销评分
          </button>
        </div>
        <div class="row toolbar" :inert="busy">
          <h3>{{ trash ? '牌组回收站' : '牌组' }}</h3>
          <button class="quiet" data-trash @click="trash = !trash">
            {{ trash ? '返回牌组' : '回收站' }}</button
          ><span class="hint"
            >今日新卡 {{ board.decks[0].started }} /
            {{ board.decks[0].limit }}</span
          >
          <div class="grow" />
          <label
            ><Search /><input v-model="search" placeholder="搜索牌组"
          /></label>
        </div>
        <div v-if="trash" class="scroll">
          <div
            class="deck-row"
            v-for="d in board.decks.filter((x) => x.archived)"
            :key="d.id"
          >
            <span class="grow clip">{{ d.path }}</span
            ><button
              class="quiet"
              data-restore-deck
              @click="decks({ op: 'archive', id: d.id, value: false })"
            >
              恢复牌组
            </button>
          </div>
          <p class="hint">
            恢复上级牌组后才能看到其中的卡片。已删除的单张卡片可在浏览页筛选回收站。
          </p>
        </div>
        <div v-else class="scroll">
          <div
            class="deck-row"
            v-for="d in shown"
            :key="d.id"
            :class="{ chosen: deck === d.id }"
          >
            <button
              :data-deck="d.id"
              :title="d.path"
              @click="go(d.id)"
              :style="{
                paddingLeft: 12 + (d.id ? 1 + d.depth : 0) * 16 + 'px',
              }"
            >
              <Layers /><span class="clip">{{ search ? d.path : d.name }}</span
              ><span class="hint">{{ d.total }} 张</span>
            </button>
            <small
              ><span v-if="d.repair">{{ d.repair }} 待修复　</span
              ><span v-if="d.suspended">{{ d.suspended }} 暂停　</span
              >{{ d.due }} 到期　{{ d.fresh }} 新卡</small
            >
            <button class="quiet" @click="go(d.id, true)">
              复习<ChevronRight />
            </button>
          </div>
          <p v-if="!shown?.length" class="hint">没有匹配的牌组</p>
        </div>
      </template>
      <p v-if="busy" class="hint">正在处理本地数据…</p>
    </template>
  </main>
</template>
