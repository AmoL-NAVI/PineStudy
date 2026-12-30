<script setup lang="ts">
import { computed, ref } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { Check, Import, Play, Pause } from '@lucide/vue'
import { register, scene, scenes, skipped } from './registry'
import Model from './Model.vue'
import type { Scene } from './renderer'
import type { Session } from '../focus/session'
const props = defineProps<{ session: Session }>()
const { prefs, change, render, busy, error } = props.session
const emit = defineEmits<{ go: [index: number] }>()
const inspecting = ref(prefs.value.scene)
const preview = computed(() => scene(inspecting.value))
const importing = ref(false)
const playing = ref(prefs.value.animate)
const page = ref(
  Math.floor(
    Math.max(
      0,
      scenes.findIndex((s) => s.sceneId === inspecting.value),
    ) / 6,
  ),
)
const items = computed(() => scenes.slice(page.value * 6, page.value * 6 + 6))
async function selectScene(scene: string) {
  if (busy.value) return
  await change({ scene, show: true })
  if (!error.value) emit('go', 0)
}
async function toggleAnimation() {
  await change({ animate: !prefs.value.animate })
  playing.value = prefs.value.animate
}
async function install() {
  if (importing.value) return
  importing.value = true
  error.value = ''
  try {
    const s = await invoke<Scene | null>('import_scene')
    if (s) {
      register(s)
      inspecting.value = s.sceneId
      page.value = Math.floor(
        scenes.findIndex((x) => x.sceneId === s.sceneId) / 6,
      )
    }
  } catch (e) {
    error.value = String(e)
  } finally {
    importing.value = false
  }
}
</script>
<template>
  <main class="page scene-library">
    <div class="library-heading">
      <h1>场景库</h1>
      <button
        data-import-scene
        class="secondary"
        :disabled="importing"
        @click="install"
      >
        <Import />{{ importing ? '正在导入…' : '导入场景' }}
      </button>
    </div>
    <p
      v-if="skipped || prefs.scene !== scene(prefs.scene).sceneId"
      class="caption"
    >
      有场景缺失或损坏，已跳过。可用内置场景继续学习。
    </p>
    <section
      class="showcase"
      :style="{
        background:
          'linear-gradient(130deg,' +
          preview.theme.mist +
          ',' +
          preview.theme.paper +
          ')',
        color: preview.theme.ink,
      }"
    >
      <div class="preview-stage" data-preview-stage>
        <Model v-if="render" :pack="preview" :play="playing" />
        <button
          v-if="preview.animation"
          class="icon"
          :title="playing ? '暂停预览' : '播放预览'"
          @click="playing = !playing"
        >
          <Pause v-if="playing" /><Play v-else />
        </button>
      </div>
      <div class="description">
        <small
          >{{ preview.sceneId === prefs.scene ? '当前场景' : '预览' }}　·　v{{
            preview.sceneVersion
          }}</small
        >
        <h2>{{ preview.name }}</h2>
        <div>
          {{ preview.width }} × {{ preview.height }}　·　{{
            preview.animation
              ? preview.animation.durationMs / 1000 + ' 秒循环'
              : '静态视角'
          }}
        </div>
        <p>{{ preview.credit }}<br />{{ preview.license }}</p>
        <button
          class="primary"
          data-use-scene
          :disabled="busy"
          @click="selectScene(preview.sceneId)"
        >
          {{
            preview.sceneId === prefs.scene && prefs.show
              ? '回到自习室'
              : '使用此场景'
          }}
        </button>
      </div>
    </section>
    <div class="gallery">
      <article
        v-for="s in items"
        :key="s.sceneId"
        :class="{ selected: preview.sceneId === s.sceneId }"
      >
        <button
          class="thumb"
          :data-preview="s.sceneId"
          :aria-label="'预览' + s.name"
          :style="{ background: s.theme.mist }"
          @click="inspecting = s.sceneId"
        >
          <Model v-if="render" :pack="s" :play="false" />
        </button>
        <button
          class="pick"
          :data-scene="s.sceneId"
          :disabled="busy"
          :title="s.name"
          @click="selectScene(s.sceneId)"
        >
          <b>{{ s.name }}</b
          ><span v-if="s.sceneId === prefs.scene"><Check />当前</span
          ><span v-else>使用</span>
        </button>
      </article>
    </div>
    <div v-if="scenes.length > 6" class="gallery-page">
      <button :disabled="page === 0" @click="page--">上一页</button>
      {{ page + 1 }} / {{ Math.ceil(scenes.length / 6) }}
      <button :disabled="(page + 1) * 6 >= scenes.length" @click="page++">
        下一页
      </button>
    </div>
    <label class="line"
      >显示模型<input
        type="checkbox"
        :checked="prefs.show"
        @change="change({ show: !prefs.show })"
    /></label>
    <label class="line"
      >播放场景动画<input
        type="checkbox"
        :checked="prefs.animate"
        @change="toggleAnimation"
    /></label>
    <p class="caption">
      仅在本机保存。支持带 manifest.json 的 .pinescene 和 .zip 文件。
    </p>
  </main>
</template>
<style scoped>
.library-heading,
.gallery-page,
.pick,
.pick span {
  display: flex;
  align-items: center;
  justify-content: space-between;
}
.library-heading {
  margin-bottom: 20px;
}
.library-heading h1 {
  margin: 0;
}
.library-heading button,
.description button {
  height: 36px;
  font-size: 13px;
  padding: 0 16px;
}
.showcase {
  display: grid;
  grid-template-columns: 54% minmax(0, 1fr);
  align-items: center;
  border-radius: var(--large);
  padding: 18px 22px 18px 0;
}
.preview-stage {
  position: relative;
  height: 216px;
}
.preview-stage button {
  position: absolute;
  left: 16px;
  bottom: 0;
  z-index: 2;
  background: #fffc;
}
.description {
  overflow-wrap: anywhere;
  font-size: 13px;
}
.description small,
.description p {
  opacity: 0.8;
  font-size: 12px;
  line-height: 1.7;
}
.description p {
  margin: 12px 0 18px;
  user-select: text;
}
.description h2 {
  font-size: 22px;
  font-weight: 600;
  margin: 5px 0 4px;
}
.gallery {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(176px, 100%), 1fr));
  gap: 14px;
  margin: 22px 0 12px;
}
.gallery article {
  border: 1px solid var(--border);
  border-radius: 16px;
  padding: 4px;
  min-width: 0;
  background: #fff7;
}
.gallery article.selected {
  border-color: var(--accent);
}
.gallery button {
  width: 100%;
  border-radius: 12px;
}
.thumb {
  height: 148px;
  padding: 8px;
}
.pick {
  padding: 10px 10px 6px;
}
.pick b {
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
  font-weight: 500;
}
.pick span {
  color: var(--accent);
  font-size: 12px;
  flex: none;
  gap: 3px;
}
.pick svg {
  width: 14px;
}
.gallery-page {
  justify-content: center;
  gap: 22px;
  font-size: 13px;
}
</style>
