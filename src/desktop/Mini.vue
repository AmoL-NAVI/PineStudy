<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import {
  Pin,
  PinOff,
  Lock,
  Unlock,
  Maximize2,
  Minus,
  Play,
  Pause,
  Square,
  Ellipsis,
} from '@lucide/vue'
import type { Session } from '../focus/session'
import { scene } from '../scene/registry'
import Model from '../scene/Model.vue'
const props = defineProps<{ session: Session }>()
const { prefs, render, desktop, change, current, toggle, timer, act, busy } =
  props.session
const pack = computed(() => scene(prefs.value.scene))
const menu = ref(false)
watch(render, () => (menu.value = false))
let placing = false
let point: { x: number; y: number; id: number; moving: boolean } | undefined
function grab(e: PointerEvent) {
  if (prefs.value.locked || !e.isPrimary || e.button !== 0) return
  menu.value = false
  const el = e.currentTarget as HTMLElement
  el.setPointerCapture(e.pointerId)
  point = { x: e.screenX, y: e.screenY, id: e.pointerId, moving: false }
}
let pendingX = 0,
  pendingY = 0,
  sending = false
async function flush() {
  if (sending) return
  sending = true
  try {
    while (pendingX || pendingY) {
      const delta = { dx: pendingX, dy: pendingY }
      pendingX = pendingY = 0
      await invoke('move_mini', delta)
    }
    if (placing) {
      placing = false
      await desktop('place')
    }
  } catch (e) {
    props.session.error.value = String(e)
  } finally {
    sending = false
    if (pendingX || pendingY || placing) void flush()
  }
}
function drag(e: PointerEvent) {
  if (!point || point.id !== e.pointerId) return
  const x = e.screenX - point.x,
    y = e.screenY - point.y
  if (!point.moving && Math.hypot(x, y) < 4) return
  point = { x: e.screenX, y: e.screenY, id: e.pointerId, moving: true }
  pendingX += Math.round(x * window.devicePixelRatio)
  pendingY += Math.round(y * window.devicePixelRatio)
  void flush()
}
function drop(e: PointerEvent) {
  drag(e)
  endDrag()
}
function endDrag() {
  if (point?.moving) {
    placing = true
    void flush()
  }
  point = undefined
}
</script>
<template>
  <div
    class="mini"
    @contextmenu.prevent="menu = !menu"
    @pointerleave="menu = false"
    @dblclick="desktop('main')"
    @pointermove="drag"
    @pointerup="drop"
    @pointercancel="endDrag"
    @lostpointercapture="endDrag"
  >
    <div class="mini-stage" @pointerdown="grab">
      <Model
        v-if="render && prefs.show && pack"
        :pack="pack"
        :limit="prefs.zoom === 150 ? 3 : prefs.zoom >= 125 ? 2 : 1"
        :play="prefs.animate"
      />
    </div>
    <div class="mini-tools" v-show="menu" @dblclick.stop>
      <div class="zoom-levels">
        <button
          v-for="(z, i) in [100, 125, 150]"
          :key="z"
          :data-zoom="z"
          :class="{
            chosen: prefs.zoom === z || (z === 100 && prefs.zoom < 125),
          }"
          @click="change({ zoom: z })"
        >
          {{ i + 1 }}×
        </button>
      </div>
      <button
        data-lock
        :title="prefs.locked ? '解锁位置' : '锁定位置'"
        @click="change({ locked: !prefs.locked })"
      >
        <Lock v-if="prefs.locked" /><Unlock v-else />{{
          prefs.locked ? '解锁位置' : '锁定位置'
        }}
      </button>
      <button
        data-pin
        :title="prefs.pinned ? '取消置顶' : '置顶'"
        @click="change({ pinned: !prefs.pinned })"
      >
        <Pin v-if="prefs.pinned" /><PinOff v-else />{{
          prefs.pinned ? '取消置顶' : '窗口置顶'
        }}
      </button>
      <button title="隐藏到托盘" data-tray @click="desktop('tray')">
        <Minus />隐藏到托盘
      </button>
      <button data-main title="返回自习室" @click="desktop('main')">
        <Maximize2 />返回自习室
      </button>
    </div>
    <div class="mini-clock">
      <span @pointerdown="grab">{{ timer }}</span>
      <button
        data-toggle
        :disabled="busy"
        title="开始或暂停"
        @click="toggle"
        @dblclick.stop
      >
        <Pause v-if="current?.running" /><Play v-else />
      </button>
      <button
        v-if="current"
        :disabled="busy"
        data-end
        title="结束"
        @click="act('finish')"
        @dblclick.stop
      >
        <Square />
      </button>
      <button
        data-menu
        title="桌面菜单"
        :aria-expanded="menu"
        @click="menu = !menu"
        @dblclick.stop
      >
        <Ellipsis />
      </button>
    </div>
  </div>
</template>
