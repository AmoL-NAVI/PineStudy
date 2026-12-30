<script setup lang="ts">
import { computed, ref, nextTick } from 'vue'
import { BookOpen, ChevronDown } from '@lucide/vue'
import type { Session } from './session'

const { session } = defineProps<{ session: Session }>()
const {
  prefs,
  desk,
  current,
  busy,
  change,
  editSubject,
  archiveSubject,
  restoreSubject,
  error,
} = session
type Command = 'add' | 'rename' | 'archive' | 'restore'
const kind = ref<Command>('add')
const active = computed(() =>
  desk.value.subjects.filter((s) => !desk.value.archived_subjects.includes(s)),
)
const archived = computed(() => desk.value.archived_subjects)
const heading = computed(
  () =>
    ({
      add: '添加专注科目',
      rename: '修改专注科目',
      archive: '归档科目',
      restore: '科目回收站',
    })[kind.value],
)
const dialog = ref<HTMLDialogElement>()
const input = ref<HTMLInputElement>()
const from = ref<string>()
const name = ref('')
const hint = ref('')
function pick(event: Event) {
  const select = event.target as HTMLSelectElement
  const command = select.selectedOptions[0]?.dataset.command as
    | Command
    | undefined
  if (!command) {
    void change({ subject: select.value })
    return
  }
  select.value = prefs.value.subject
  kind.value = command
  from.value =
    command === 'rename' || command === 'archive'
      ? prefs.value.subject
      : undefined
  name.value = from.value ?? ''
  hint.value = ''
  void nextTick(() => {
    dialog.value?.showModal()
    if (command === 'archive') {
      dialog.value
        ?.querySelector<HTMLButtonElement>('[data-cancel-subject]')
        ?.focus()
    } else if (command === 'rename' || command === 'add') {
      input.value?.focus()
      input.value?.select()
    }
  })
}
async function submit() {
  if (busy.value || current.value) return
  if (kind.value === 'archive') {
    if (from.value && (await archiveSubject(from.value))) dialog.value?.close()
    else hint.value = error.value || '未归档，请重试'
    return
  }
  const trimmed = name.value.trim()
  if (!trimmed || Array.from(trimmed).length > 24) {
    hint.value = '请输入 1 至 24 个字符的科目名称'
    return
  }
  if (archived.value.some((s) => s.toLowerCase() === trimmed.toLowerCase())) {
    hint.value = '该科目已归档，请到科目回收站恢复'
    return
  }
  if (
    desk.value.subjects.some(
      (s) => s !== from.value && s.toLowerCase() === trimmed.toLowerCase(),
    )
  ) {
    hint.value = '该科目已存在，请换一个名称'
    return
  }
  if (trimmed === from.value || (await editSubject(trimmed, from.value)))
    dialog.value?.close()
  else hint.value = error.value || '未保存，请重试'
}
async function restore(subject: string) {
  if (busy.value || current.value) return
  hint.value = ''
  if (await restoreSubject(subject)) dialog.value?.close()
  else hint.value = error.value || '未恢复，请重试'
}
</script>
<template>
  <label
    class="subject"
    :title="current ? '结束当前专注后可编辑科目' : '选择或管理专注科目'"
  >
    <BookOpen /><span class="subject-name">{{ prefs.subject }}</span
    ><ChevronDown v-if="!current" />
    <select
      aria-label="专注科目"
      :disabled="!!current || busy"
      :value="prefs.subject"
      @change="pick"
    >
      <option v-for="s in active" :key="s" :value="s">{{ s }}</option>
      <optgroup label="科目管理">
        <option value="" data-command="add">＋ 添加科目…</option>
        <option value="" data-command="rename">修改当前科目…</option>
        <option value="" data-command="archive" :disabled="active.length <= 1">
          {{ active.length <= 1 ? '至少保留一个科目' : '归档当前科目…' }}
        </option>
        <option value="" data-command="restore">
          科目回收站（{{ archived.length }}）…
        </option>
      </optgroup>
    </select>
  </label>
  <dialog
    ref="dialog"
    aria-labelledby="subject-heading"
    class="subject-editor"
    @cancel="busy && $event.preventDefault()"
  >
    <h2 id="subject-heading">{{ heading }}</h2>
    <div v-if="kind === 'restore'" class="archive-panel">
      <small>已归档科目不会出现在专注列表中，原有学习时长和统计都保留。</small>
      <p v-if="!archived.length" class="archive-empty">目前没有归档科目。</p>
      <ul v-else class="archive-list">
        <li v-for="subject in archived" :key="subject">
          <span>{{ subject }}</span>
          <button
            type="button"
            data-restore-subject
            :disabled="busy || !!current"
            @click="restore(subject)"
          >
            恢复
          </button>
        </li>
      </ul>
      <p v-if="hint" role="alert">{{ hint }}</p>
      <footer>
        <button type="button" :disabled="busy" @click="dialog?.close()">
          关闭
        </button>
      </footer>
    </div>
    <form v-else @submit.prevent="submit">
      <template v-if="kind === 'archive'">
        <div class="archive-note">确定归档「{{ from }}」？</div>
        <small
          >该科目将从专注列表隐藏，历史专注记录、时长与热力图不受影响。随时可在科目回收站恢复。</small
        >
      </template>
      <template v-else>
        <label for="subject-name">科目名称</label>
        <input
          id="subject-name"
          ref="input"
          v-model="name"
          autocomplete="off"
          placeholder="例如：数据结构"
          aria-describedby="subject-help"
          :disabled="busy"
          @input="hint = ''"
        />
        <small id="subject-help">{{
          kind === 'add'
            ? '添加后会选中这个科目。'
            : '历史专注统计将使用新名称，已记录的时长不变。'
        }}</small>
      </template>
      <p v-if="hint" role="alert">{{ hint }}</p>
      <footer>
        <button
          type="button"
          data-cancel-subject
          :disabled="busy"
          @click="dialog?.close()"
        >
          取消
        </button>
        <button type="submit" :disabled="busy || !!current">
          {{ kind === 'archive' ? '确认归档' : '保存' }}
        </button>
      </footer>
    </form>
  </dialog>
</template>
<style scoped>
.subject-name {
  max-width: 9em;
  overflow: hidden;
  text-overflow: ellipsis;
}
.subject:focus-within {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
}
.subject-editor {
  width: min(340px, 88vw);
  background: var(--paper, #faf9f3);
  color: var(--ink);
  border: 1px solid var(--border);
  border-radius: 18px;
  padding: 22px 24px;
}
.subject-editor::backdrop {
  background: #15251e38;
}
form,
.archive-panel {
  display: grid;
  gap: 10px;
}
h2 {
  font-size: 19px;
  margin: 0 0 14px;
}
.archive-note {
  font-size: 15px;
  font-weight: 600;
  overflow-wrap: anywhere;
}
.archive-empty {
  color: #59675d;
  padding: 12px 0;
}
.archive-list {
  display: grid;
  gap: 6px;
  max-height: 40vh;
  overflow-y: auto;
  list-style: none;
  padding: 0;
  margin: 0;
}
.archive-list li {
  display: flex;
  gap: 12px;
  align-items: center;
  justify-content: space-between;
  padding: 7px 0;
  border-bottom: 1px solid var(--border);
}
.archive-list li span {
  min-width: 0;
  overflow-wrap: anywhere;
}
.archive-list button {
  flex: none;
  padding: 5px 12px;
  border-radius: 7px;
  background: var(--mist);
  color: var(--ink);
}
input {
  font: inherit;
  border-radius: 8px;
  border: 1px solid var(--border);
  padding: 8px 11px;
  min-width: 0;
  color: inherit;
  background: #ffffffa8;
}
small {
  line-height: 1.6;
  color: #59675d;
}
p {
  color: #a13d36;
  margin: 0;
  font-size: 13px;
}
footer {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  margin-top: 6px;
}
footer button {
  padding: 7px 16px;
  border-radius: 8px;
}
button[type='submit'] {
  color: white;
  background: var(--accent);
}
</style>
