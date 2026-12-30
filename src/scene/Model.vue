<script setup lang="ts">
import { ref, watch, onMounted, onUnmounted } from 'vue'
import { fitModel } from './layout'
import { unavailable } from './registry'
import { Playback, type Scene } from './renderer'
const props = defineProps<{ pack: Scene; play: boolean; limit?: number }>()
const canvas = ref<HTMLCanvasElement>()
const mode = ref('loading')
watch(
  () => props.limit,
  () => fit(),
  { flush: 'post' },
)
const box = ref<HTMLElement>()
let resize: ResizeObserver
function fit() {
  if (!box.value || !canvas.value) return
  const rect = fitModel(
    props.pack,
    box.value.getBoundingClientRect(),
    window.devicePixelRatio || 1,
    props.limit,
  )
  Object.assign(canvas.value.style, {
    width: rect.width + 'px',
    height: rect.height + 'px',
    left: rect.left + 'px',
    top: rect.top + 'px',
  })
}
onMounted(() => {
  resize = new ResizeObserver(fit)
  resize.observe(box.value!)
  window.addEventListener('resize', fit)
  fit()
})
onUnmounted(() => {
  resize.disconnect()
  window.removeEventListener('resize', fit)
})
watch(
  () => [canvas.value, props.pack, props.play],
  (_, __, cleanup) => {
    if (!canvas.value) return
    fit()
    canvas.value
      .getContext('2d')
      ?.clearRect(0, 0, canvas.value.width, canvas.value.height)
    mode.value = 'loading'
    const renderer = new Playback(canvas.value, props.pack, props.play, (m) => {
      mode.value = m
      if (m === 'error') unavailable(props.pack)
    })
    cleanup(() => renderer.stop())
    void renderer.start()
  },
  { flush: 'post', immediate: true },
)
</script>
<template>
  <div ref="box" class="model" :data-mode="mode">
    <canvas
      ref="canvas"
      :width="pack.width"
      :height="pack.height"
      :aria-label="pack.name"
      :style="{ aspectRatio: pack.width + '/' + pack.height }"
    />
    <small v-if="mode === 'error' || mode === 'fallback'">{{
      mode === 'fallback'
        ? '动画不可用，正在显示静图'
        : '场景校验失败，计时仍可使用'
    }}</small>
  </div>
</template>
