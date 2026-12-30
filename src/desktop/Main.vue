<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import { ref, computed, defineAsyncComponent, watch } from 'vue'
import {
  NotebookPen,
  Timer,
  ChartColumn,
  Layers,
  Image,
  Settings,
  BookDashed,
  PictureInPicture2,
  Minus,
  Square,
  X,
  ChevronDown,
  PanelRightClose,
  PanelRightOpen,
  HardDrive,
  Sun,
  MoonStar,
  PanelLeftClose,
  PanelLeftOpen,
} from '@lucide/vue'
import type { Session } from '../focus/session'
import Study from '../study/Study.vue'
import Focus from '../focus/Focus.vue'
import Statistics from '../statistics/Statistics.vue'
const Review = defineAsyncComponent(() => import('../memory/Review.vue'))
import Library from '../scene/Library.vue'
import Preferences from './Preferences.vue'
const props = defineProps<{ session: Session }>()
const { state, desktop, prefs, change } = props.session
const pages = [
  { name: '专注', icon: Timer, view: Focus },
  { name: '学习统计', icon: ChartColumn, view: Statistics },
  { name: '记忆中心', icon: Layers, view: Review },
  { name: '场景库', icon: Image, view: Library },
  { name: '设置', icon: Settings, view: Preferences },
  { name: '学习记录', icon: NotebookPen, view: Study },
]
const page = ref(state.value?.page ?? 0),
  expanded = ref(false),
  compact = ref(false)
watch(
  page,
  (page) =>
    void invoke('page_changed', { page }).catch(
      (e) => (props.session.error.value = String(e)),
    ),
  { flush: 'sync' },
)
const day = computed(() =>
  new Date(state.value!.summary.date + 'T12:00:00')
    .toLocaleDateString('zh-CN', {
      month: 'long',
      day: 'numeric',
      weekday: 'long',
    })
    .replace('星期', '  星期'),
)
const night = new Date().getHours() < 6 || new Date().getHours() > 18
const calendar = ref(false)
function go(i: number, openCalendar = false) {
  calendar.value = openCalendar
  if (i === 0 && page.value === 0) expanded.value = !expanded.value
  page.value = i
}
</script>
<template>
  <div class="shell" :class="{ compact }">
    <aside>
      <div class="brand" @mousedown.left="desktop('drag')">
        <img src="/mark.svg" /><strong>松灯自习室</strong>
      </div>
      <nav>
        <template v-for="i in [0, 5, 1, 2, 3]" :key="i">
          <button
            :data-page="i"
            :title="pages[i].name"
            :class="{ selected: page === i }"
            @click="go(i)"
          >
            <component :is="pages[i].icon" /><span>{{ pages[i].name }}</span>
            <ChevronDown v-if="i === 0" class="fold" :class="{ expanded }" />
          </button>
          <div v-if="!i && expanded && !compact" class="sub">
            <button
              v-for="m in ['pomodoro', 'free', 'break'] as const"
              :key="m"
              :disabled="!!state?.desk.current"
              :class="{ chosen: prefs.mode === m }"
              @click="
                () => {
                  page = 0
                  change({ mode: m })
                }
              "
            >
              {{ { pomodoro: '番茄钟', free: '自由计时', break: '短休息' }[m] }}
            </button>
          </div>
        </template>
        <button disabled title="知识库将在后续版本开放">
          <BookDashed /><span>知识库</span>
        </button>
      </nav>
      <footer>
        <button
          data-page="4"
          title="设置"
          :class="{ selected: page === 4 }"
          @click="go(4)"
        >
          <Settings /><span>设置</span>
        </button>
        <div class="local">
          <HardDrive /><span>本地存储</span
          ><button
            class="icon"
            title="收起或展开导航"
            @click="compact = !compact"
          >
            <PanelLeftOpen v-if="compact" /><PanelLeftClose v-else />
          </button>
        </div>
      </footer>
    </aside>
    <section class="content">
      <header
        @mousedown.left.self="desktop('drag')"
        @dblclick.self="desktop('maximize')"
      >
        <div class="date" @mousedown.left="desktop('drag')">
          <MoonStar v-if="night" /><Sun v-else />{{ day }}
        </div>
        <button
          v-if="!page"
          class="icon"
          title="切换今日摘要"
          @click="change({ summary: !prefs.summary })"
        >
          <PanelRightClose v-if="prefs.summary" /><PanelRightOpen v-else />
        </button>
        <button
          class="switch"
          data-mini
          title="切换为桌面悬浮窗"
          @click="desktop('mini')"
        >
          <PictureInPicture2 />桌面模式
        </button>
        <i />
        <button class="icon" title="最小化" @click="desktop('minimize')">
          <Minus />
        </button>
        <button
          class="icon maximize"
          title="最大化或还原"
          @click="desktop('maximize')"
        >
          <Square />
        </button>
        <button
          class="icon close"
          title="隐藏到托盘，计时继续"
          @click="desktop('tray')"
        >
          <X />
        </button>
      </header>
      <component
        :is="pages[page].view"
        v-bind="page === 5 ? { calendar } : {}"
        :session="session"
        @go="go"
      />
    </section>
  </div>
</template>
