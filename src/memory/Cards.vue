<script setup lang="ts">
import { computed, ref, onMounted, onUnmounted, nextTick } from 'vue'
import { ArrowLeft, Plus, Search, Star } from '@lucide/vue'
import Face from './Face.vue'
import { labels, type Draft, type Rendered } from './native'
import { library, when, type Deck, type Item } from './api'
const props = defineProps<{ deck: number; decks: Deck[]; create: boolean }>()
const emit = defineEmits<{ back: []; changed: [] }>()
type Row = {
  id: number
  revision: number
  path: string
  front: string
  tags: string
  due: number
  fresh: boolean
  issue: string
  suspended: boolean
  marked: boolean
}
type Detail = Item & {
  provenance: {
    source: string
    file: string | null
    package: string | null
    model: string | null
    names: string[]
    fingerprint: string | null
  }
  deckId: number
  tags: string[]
  guid: string
  ordinal: number
  original: unknown
  history: { at: number; rating: number; due: number; undone: boolean }[]
}
const clozeExample = '{{c1::答案}}'
const filters = {
  all: '全部卡片',
  due: '已到期',
  fresh: '新卡',
  learning: '学习中',
  suspended: '已暂停',
  marked: '已标记',
  repair: '待修复',
  deleted: '回收站',
}
const scope = ref(props.deck),
  query = ref(''),
  filter = ref('all'),
  page = ref(0),
  busy = ref(false),
  error = ref(''),
  msg = ref('')
const decks = computed(() => props.decks.filter((d) => !d.hidden))
const result = ref<{ items: Row[]; count: number }>({ items: [], count: 0 })
const draft = ref<{
  id: number
  revision: number
  deck: number
  draft: Draft
  tags: string
}>()
const original = ref<Detail>(),
  preview = ref<Rendered>(),
  search = ref<HTMLInputElement>(),
  frontBox = ref<HTMLTextAreaElement>(),
  backBox = ref<HTMLTextAreaElement>(),
  side = ref<'front' | 'back'>('front'),
  imageBox = ref<HTMLInputElement>(),
  uploads = ref<Record<string, string>>({})
async function run(f: () => Promise<void>) {
  if (busy.value) return
  busy.value = true
  error.value = ''
  msg.value = ''
  try {
    await f()
  } catch (e) {
    error.value = String(e)
  } finally {
    busy.value = false
  }
}
async function load(p = page.value): Promise<void> {
  let data = await library<typeof result.value>('browse', {
    deck: scope.value,
    query: query.value,
    filter: filter.value,
    page: p,
  })
  if (!data.items.length && p > 0) return await load(0)
  result.value = data
  page.value = p
}
function find(p = 0) {
  run(() => load(p))
}
function open(id = 0) {
  run(async () => {
    const c = id ? await library<Detail>('detail', { id }) : undefined
    original.value = c
    preview.value = undefined
    side.value = 'front'
    uploads.value = {}
    draft.value = {
      id,
      revision: c?.revision ?? 0,
      deck: c?.deckId ?? (scope.value || decks.value[1]?.id || 0),
      draft: c
        ? { ...c.native.draft }
        : { kind: 'qa', front: '', back: '', key: '', gap: 1 },
      tags: c?.tags.join(' ') ?? '',
    }
    await nextTick()
    frontBox.value?.focus()
  })
}
function kindChanged() {
  const d = draft.value!.draft
  if (d.kind === 'cloze') d.gap = d.gap || 1
  if (d.kind !== 'choice') d.key = ''
}
function insert(text: string, where = side.value) {
  const d = draft.value!.draft,
    el = where === 'front' ? frontBox.value : backBox.value
  if (!el) return
  const start = el.selectionStart
  d[where] = d[where].slice(0, start) + text + d[where].slice(el.selectionEnd)
  nextTick(() => {
    el.focus()
    el.setSelectionRange(start + text.length, start + text.length)
  })
}
function addChoice() {
  const d = draft.value!.draft
  const rich = d.front.includes('<')
  const index = (
    d.front.match(
      rich ? /class=["'](?:choice|option)["']/g : /^\s*[A-H][.．、:：)）]/gm,
    ) || []
  ).length
  if (index >= 8) {
    error.value = '最多支持 8 个选项'
    return
  }
  const label = String.fromCharCode(65 + index)
  const option = rich
    ? '<div class="choice"><b>' + label + '.</b> 选项内容</div>'
    : label + '. 选项内容'
  d.front = d.front.trimEnd() + '\n' + option
  const start = d.front.lastIndexOf('选项内容')
  nextTick(() => {
    frontBox.value?.focus()
    frontBox.value?.setSelectionRange(start, start + 4)
  })
}
function addImage(e: Event) {
  const el = e.target as HTMLInputElement
  const file = el.files?.[0]
  el.value = ''
  if (!file) return
  const editing = draft.value
  const target = side.value
  run(async () => {
    if (
      !['image/png', 'image/jpeg'].includes(file.type) ||
      file.size > 4 * 1024 * 1024
    )
      throw Error('请选择 4 MiB 以内的 PNG 或 JPEG')
    const bytes = await file.arrayBuffer()
    const sha = Array.from(
      new Uint8Array(await crypto.subtle.digest('SHA-256', bytes)),
      (n) => n.toString(16).padStart(2, '0'),
    ).join('')
    const name =
      'pine-' + sha + '.' + (file.type === 'image/png' ? 'png' : 'jpg')
    const encoded = await new Promise<string>((resolve, reject) => {
      const reader = new FileReader()
      reader.onload = () => resolve(String(reader.result).split(',')[1])
      reader.onerror = () => reject(Error('无法读取图片'))
      reader.readAsDataURL(file)
    })
    if (editing !== draft.value) return
    if (
      !uploads.value[name] &&
      Object.values(uploads.value).reduce((n, v) => n + v.length, 0) +
        encoded.length >
        12 * 1024 * 1024
    )
      throw Error('本次新增图片过多，请先保存')
    uploads.value[name] = encoded
    insert('<img src="' + name + '">', target)
  })
}
function togglePreview() {
  if (preview.value) {
    preview.value = undefined
    return
  }
  run(async () => {
    const { id, draft: d } = draft.value!
    preview.value = await library<Rendered>('render', {
      id,
      draft: d,
      uploads: uploads.value,
    })
  })
}
function save() {
  if (!draft.value) return
  run(async () => {
    const d = draft.value!
    const id = await library<number>('change', {
      action: {
        op: 'save',
        ...d,
        prior_tags: original.value?.tags,
        uploads: uploads.value,
      },
    })
    draft.value = undefined
    emit('changed')
    if (!d.id) {
      scope.value = d.deck
      query.value = ''
      filter.value = 'all'
      page.value = 0
    }
    msg.value = '已保存卡片 #' + id
    await load()
  })
}
function flag(row: Row, key: 'deleted' | 'suspended' | 'marked') {
  run(async () => {
    const value = key === 'deleted' ? filter.value !== 'deleted' : !row[key]
    await library('change', {
      action: {
        op: 'flag',
        id: row.id,
        revision: row.revision,
        flag: key,
        value,
      },
    })
    emit('changed')
    msg.value =
      key === 'deleted'
        ? value
          ? '已移入回收站，可在筛选中恢复'
          : '已恢复卡片'
        : key === 'marked'
          ? value
            ? '已标记'
            : '已取消标记'
          : value
            ? '已暂停，排程和历史保留'
            : '已恢复复习'
    await load()
  })
}
function back() {
  if (busy.value) return
  if (draft.value) {
    draft.value = undefined
    find(page.value)
  } else emit('back')
}
function keyboard(e: KeyboardEvent) {
  if (e.repeat || e.isComposing || busy.value) return
  if (e.key === 'Escape') {
    e.preventDefault()
    back()
  }
  if (e.ctrlKey && e.key === 'Enter' && draft.value) {
    e.preventDefault()
    save()
  }
  if (e.ctrlKey && e.key === 'f' && !draft.value) {
    e.preventDefault()
    search.value?.focus()
  }
  if (
    e.key === 'n' &&
    !draft.value &&
    !e.ctrlKey &&
    !e.altKey &&
    !(e.target instanceof HTMLInputElement)
  )
    open()
}
onMounted(() => {
  props.create ? open() : find()
  window.addEventListener('keydown', keyboard)
})
onUnmounted(() => window.removeEventListener('keydown', keyboard))
</script>
<template>
  <div class="row heading">
    <button class="quiet" @click="back">
      <ArrowLeft />{{ draft ? '取消' : '返回' }}
    </button>
    <h1>{{ draft ? (draft.id ? '编辑卡片' : '新增卡片') : '浏览卡片' }}</h1>
    <div class="grow" />
    <template v-if="draft">
      <button
        class="quiet"
        data-preview
        :disabled="busy"
        @click="togglePreview"
      >
        {{ preview ? '继续编辑' : '预览' }}
      </button>
      <button
        class="primary"
        data-save-card
        :disabled="busy || !draft.deck"
        @click="save"
      >
        保存 · Ctrl+Enter
      </button>
    </template>
    <button v-else class="primary" data-new-card @click="open()">
      <Plus />新增卡片
    </button>
  </div>
  <div v-if="error" role="alert" class="notice warn">{{ error }}</div>
  <div v-if="msg" class="notice">{{ msg }}</div>
  <div v-if="draft" class="scroll form" :inert="busy">
    <div class="row">
      <label class="native-key"
        >题型<select
          v-model="draft.draft.kind"
          data-kind
          :disabled="!!preview"
          @change="kindChanged"
        >
          <option v-for="(v, k) in labels" :key="k" :value="k">{{ v }}</option>
        </select></label
      >
      <label class="grow"
        >牌组<select v-model="draft.deck">
          <option v-for="d in decks.slice(1)" :key="d.id" :value="d.id">
            {{ d.path }}
          </option>
        </select></label
      >
      <label class="grow"
        >笔记标签 · 空格分隔<input data-tags v-model="draft.tags"
      /></label>
    </div>
    <p v-if="!draft.deck">请返回记忆中心创建或恢复牌组。</p>
    <p v-if="original?.issue" class="notice warn">
      待修复 ·
      {{ original.issue }}。请展开下方原始字段，核对题型与答案后再保存。
    </p>
    <p class="native-trace" v-if="original">
      {{ original.provenance.file || '本地笔记' }} · {{ original.native.trace }}
    </p>
    <template v-if="preview">
      <div class="sheet reading">
        <Face
          :blocks="preview.native.front"
          :images="preview.images"
          :answer="preview.native.draft.key"
        />
        <div class="solution">
          <div class="eyebrow">参考答案 {{ preview.native.draft.key }}</div>
          <Face :blocks="preview.native.back" :images="preview.images" />
        </div>
      </div>
    </template>
    <template v-else>
      <div class="row helpers">
        <button
          v-if="draft.draft.kind === 'choice'"
          class="secondary"
          data-add-option
          @click="addChoice"
        >
          添加选项
        </button>
        <button
          v-if="draft.draft.kind === 'cloze'"
          class="secondary"
          data-insert-gap
          @click="insert('{{c' + draft.draft.gap + '::答案}}', 'front')"
        >
          插入挖空
        </button>
        <button class="quiet" @click="insert('\\(x^2\\)')">公式</button>
        <button class="quiet" @click="insert('<pre><code>代码</code></pre>')">
          代码
        </button>
        <button class="quiet" @click="imageBox?.click()">插入本机图片</button>
        <input
          ref="imageBox"
          type="file"
          accept="image/png,image/jpeg"
          style="display: none"
          @change="addImage"
        />
        <span class="hint">插入到{{ side === 'front' ? '题面' : '背面' }}</span>
      </div>
      <div class="row" v-if="draft.draft.kind === 'cloze'">
        <label class="native-key"
          >挖空编号<input
            type="number"
            v-model.number="draft.draft.gap"
            min="1"
            max="65535"
        /></label>
        <span class="hint"
          >使用
          <code>{{ clozeExample }}</code>
          标出要隐藏的内容。每张卡只练指定编号。</span
        >
      </div>
      <label
        >{{
          draft.draft.kind === 'cloze'
            ? '填空原文'
            : draft.draft.kind === 'choice'
              ? '题目和选项'
              : '正面'
        }}<textarea
          data-front
          ref="frontBox"
          @focus="side = 'front'"
          v-model="draft.draft.front"
          rows="5"
          placeholder="问题或提示"
        />
      </label>
      <div class="row" v-if="draft.draft.kind === 'choice'">
        <label class="native-key"
          >正确选项<select data-key v-model="draft.draft.key">
            <option value="">请选择</option>
            <option v-for="k in 'ABCDEFGH'" :key="k">{{ k }}</option>
          </select></label
        >
        <span class="hint">纯文本可每行写 A.、B. 等选项。背面可补充解析。</span>
      </div>
      <label
        >{{ draft.draft.kind === 'cloze' ? '背面补充（可选）' : '背面'
        }}<textarea
          data-back
          ref="backBox"
          @focus="side = 'back'"
          v-model="draft.draft.back"
          rows="6"
          placeholder="答案或解析"
        />
      </label>
    </template>
    <p class="hint">
      支持安全 HTML、公式、代码及本地 PNG /
      JPEG。编辑只改这张卡的卡面，同笔记共享标签。
    </p>
    <details v-if="original?.history.length">
      <summary>最近评分 · 最多 20 次</summary>
      <p v-for="(h, i) in original.history" :key="i">
        {{ when(h.at) }}　{{
          ['', '重来', '困难', '良好', '简单'][h.rating]
        }}　{{ h.undone ? '已撤销' : '下次 ' + when(h.due) }}
      </p>
    </details>
    <details v-if="original">
      <summary>
        身份与原始字段 · #{{ original.id }}　{{ original.guid }} /
        {{ original.ordinal }}
      </summary>
      <p>
        原生卡片 v{{ original.native.version }} · {{ original.native.id
        }}<br />笔记 {{ original.native.note }}
      </p>
      <pre>{{ original.provenance }}</pre>
      <pre>{{ original.original }}</pre>
    </details>
  </div>
  <template v-else>
    <form class="row form tools" @submit.prevent="find()">
      <select
        :disabled="busy"
        v-model="scope"
        aria-label="范围"
        @change="find()"
      >
        <option v-for="d in decks" :key="d.id" :value="d.id">
          {{ d.path || d.name }}
        </option>
      </select>
      <select
        :disabled="busy"
        data-filter
        v-model="filter"
        aria-label="卡片状态"
        @change="find()"
      >
        <option v-for="(label, key) in filters" :key="key" :value="key">
          {{ label }}
        </option>
      </select>
      <input
        class="grow"
        ref="search"
        data-query
        v-model="query"
        placeholder="正背面、标签、ID 或 GUID"
        type="search"
        @search="find()"
      />
      <button class="secondary" data-find :disabled="busy">
        <Search />搜索
      </button>
    </form>
    <div class="scroll" :key="page">
      <div
        class="row card-row"
        v-for="c in result.items"
        :key="c.id"
        :data-item="c.id"
      >
        <button
          class="grow"
          :disabled="busy || filter === 'deleted'"
          :data-edit="c.id"
          @click="open(c.id)"
        >
          <strong class="clip">{{
            c.front.replace(/<[^>]*>/g, ' ').trim() ||
            (c.issue ? '请核对原始字段' : '图文卡片')
          }}</strong>
          <span class="clip hint">#{{ c.id }}　{{ c.path }}　{{ c.tags }}</span>
        </button>
        <span class="hint">{{
          c.issue
            ? '待修复'
            : c.suspended
              ? '已暂停'
              : c.fresh
                ? '新卡'
                : when(c.due)
        }}</span>
        <template v-if="filter !== 'deleted'">
          <button
            class="quiet"
            title="标记"
            :aria-pressed="c.marked"
            :disabled="busy"
            @click="flag(c, 'marked')"
          >
            <Star :fill="c.marked ? 'currentColor' : 'none'" />
          </button>
          <button
            class="quiet"
            data-suspend
            :disabled="busy"
            @click="flag(c, 'suspended')"
          >
            {{ c.suspended ? '恢复' : '暂停' }}
          </button>
        </template>
        <button
          class="quiet"
          :disabled="busy"
          data-delete
          @click="flag(c, 'deleted')"
        >
          {{ filter === 'deleted' ? '恢复' : '删除' }}
        </button>
      </div>
      <div v-if="!busy && !result.count" class="empty hint">
        没有符合条件的卡片
      </div>
    </div>
    <div class="row hint">
      共 {{ result.count }} 张 · 第 {{ page + 1 }} 页
      <div class="grow" />
      Ctrl+F 搜索　N 新增
      <button class="quiet" :disabled="busy || !page" @click="find(page - 1)">
        上一页</button
      ><button
        class="quiet"
        :disabled="busy || (page + 1) * 40 >= result.count"
        @click="find(page + 1)"
      >
        下一页
      </button>
    </div>
  </template>
</template>
