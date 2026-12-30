<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import { computed, ref, watch } from 'vue'
import {
  CalendarDays,
  ListChecks,
  Play,
  Pause,
  Square,
  TreePine,
  Clock3,
  Layers,
  ChevronRight,
} from '@lucide/vue'
import { span, type Session } from './session'
import { scene } from '../scene/registry'
import SubjectPicker from './SubjectPicker.vue'
import TodayReview from '../study/TodayReview.vue'
import Model from '../scene/Model.vue'
const props = defineProps<{ session: Session }>()
defineEmits<{ go: [index: number, calendar?: boolean] }>()
const {
  current,
  prefs,
  desk,
  timer,
  busy,
  state,
  toggle,
  change,
  act,
  render,
  due,
} = props.session
type Overview = { today: number; plans: number; done: number }
const overview = ref<Overview>()
watch(
  () => state.value?.summary.date,
  async (day, _, cleanup) => {
    let active = true
    cleanup(() => (active = false))
    overview.value = undefined
    if (!day) return
    try {
      const result = await invoke<Overview>('study', {
        request: { kind: 'summary', day },
      })
      if (active) overview.value = result
    } catch (e) {
      if (active) props.session.error.value = String(e)
    }
  },
  { immediate: true },
)
const pack = computed(() => scene(prefs.value.scene))
const modes = [
  { key: 'pomodoro', label: '番茄钟' },
  { key: 'free', label: '自由计时' },
  { key: 'break', label: '短休息' },
] as const
const action = computed(() =>
  current.value
    ? current.value.running
      ? '暂停'
      : '继续'
    : prefs.value.mode === 'break'
      ? '开始休息'
      : '开始专注',
)
</script>
<template>
  <main class="focus">
    <div class="stage" :class="{ blank: !prefs.show }">
      <Model
        v-if="prefs.show && render && pack"
        :pack="pack"
        :play="prefs.animate"
      />
    </div>
    <div class="controls">
      <div class="modes" v-if="!current">
        <button
          v-for="m in modes"
          :key="m.key"
          :data-mode-key="m.key"
          :class="{ active: prefs.mode === m.key }"
          @click="change({ mode: m.key })"
        >
          {{ m.label }}
        </button>
      </div>
      <div v-else class="status">
        <i :class="{ paused: !current.running }" />{{
          desk.recovered
            ? '已恢复上次进度，等待继续'
            : modes.find((m) => m.key === prefs.mode)?.label +
              ' · ' +
              (current.running ? '进行中' : '已暂停')
        }}
      </div>
      <div class="time">{{ timer }}</div>
      <div class="action-row">
        <SubjectPicker v-if="prefs.mode !== 'break'" :session="session" />
        <button class="primary" data-toggle :disabled="busy" @click="toggle">
          <Pause v-if="current?.running" /><Play v-else />{{ action }}
        </button>
        <button
          v-if="current"
          data-end
          class="secondary"
          :disabled="busy"
          @click="act('finish')"
        >
          <Square />结束
        </button>
      </div>
    </div>
    <div v-if="prefs.summary" class="summary">
      <b>今日概览</b>
      <button @click="$emit('go', 1)">
        <Clock3 /><span>专注时长</span
        ><strong>{{ span(state!.summary.today) }}</strong>
      </button>
      <button @click="$emit('go', 2)">
        <Layers /><span>待复习</span><strong>{{ due }} 张</strong>
      </button>
      <button @click="$emit('go', 5, true)">
        <CalendarDays />学习记录<strong>{{
          overview ? overview.today + ' 条' : '—'
        }}</strong>
      </button>
      <button title="已完成计划 / 全部计划" @click="$emit('go', 5)">
        <ListChecks />计划完成<strong>{{
          overview ? overview.done + ' / ' + overview.plans : '—'
        }}</strong>
      </button>
      <TodayReview :today="state!.summary.date" />
    </div>
    <div class="scene-tag">
      <button @click="$emit('go', 3)">
        <TreePine />{{ prefs.show ? pack?.name : '场景已隐藏' }}<ChevronRight />
      </button>
      <button
        v-if="pack?.animation && prefs.show"
        data-animation
        class="icon"
        :title="prefs.animate ? '暂停场景动画' : '播放场景动画'"
        @click="change({ animate: !prefs.animate })"
      >
        <Pause v-if="prefs.animate" /><Play v-else />
      </button>
    </div>
  </main>
</template>
