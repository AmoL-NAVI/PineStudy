<script setup lang="ts">
import { computed } from 'vue'
import { useSession } from './focus/session'
import { scene } from './scene/registry'
import Main from './desktop/Main.vue'
import Mini from './desktop/Mini.vue'
const mini = location.hash === '#mini'
const session = useSession()
const { state, prefs, error } = session
const theme = computed(() => {
  const t = scene(prefs.value.scene)?.theme
  return t
    ? {
        '--ink': t.ink,
        '--accent': t.accent,
        '--paper': t.paper,
        '--mist': t.mist,
      }
    : {}
})
</script>
<template>
  <component
    v-if="state"
    :is="mini ? Mini : Main"
    :session="session"
    :style="theme"
    :data-id="state.desk.current?.id"
    :data-rev="state.desk.revision"
    :data-elapsed="state.desk.current?.elapsed"
    :data-review="state.card.revision"
    :data-today="state.summary.today"
  />
  <button v-if="error" class="error" role="alert" @click="error = ''">
    {{ error }}　×
  </button>
</template>
