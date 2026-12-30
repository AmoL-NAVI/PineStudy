<script setup lang="ts">
import { ref } from 'vue'
import type { Session } from '../focus/session'
const props = defineProps<{ session: Session }>()
const { prefs, current, change, desktop, backup } = props.session
const saved = ref('')
async function save() {
  saved.value = (await backup()) ?? ''
}
</script>
<template>
  <main class="page">
    <h1>设置</h1>
    <label class="line"
      >睡眠期间继续计时{{ current ? '（结束本次后可改）' : ''
      }}<input
        type="checkbox"
        :checked="prefs.sleep"
        :disabled="!!current"
        @change="change({ sleep: !prefs.sleep })"
    /></label>
    <label class="line"
      >桌面窗口置顶<input
        type="checkbox"
        :checked="prefs.pinned"
        @change="change({ pinned: !prefs.pinned })"
    /></label>
    <label class="line"
      >锁定桌面窗口位置<input
        type="checkbox"
        :checked="prefs.locked"
        @change="change({ locked: !prefs.locked })"
    /></label>
    <label class="line"
      >桌面模型倍率<select
        :value="prefs.zoom === 150 ? 150 : prefs.zoom >= 125 ? 125 : 100"
        @change="
          change({ zoom: Number(($event.target as HTMLSelectElement).value) })
        "
      >
        <option v-for="(z, i) in [100, 125, 150]" :key="z" :value="z">
          {{ i + 1 }}×
        </option>
      </select></label
    >
    <label class="line"
      >目标记忆率<select
        :value="prefs.retention"
        @change="
          change({
            retention: Number(($event.target as HTMLSelectElement).value),
          })
        "
      >
        <option v-for="r in [0.8, 0.85, 0.9, 0.95]" :key="r" :value="r">
          {{ Math.round(r * 100) }}%
        </option>
      </select></label
    >
    <div class="line">
      本地学习数据<button class="secondary" data-backup @click="save">
        创建备份
      </button>
    </div>
    <p v-if="saved" class="caption" data-saved>已备份至 {{ saved }}</p>
    <div class="line">
      关闭窗口会隐藏到系统托盘<button
        class="secondary"
        @click="desktop('quit')"
      >
        保存并退出
      </button>
    </div>
  </main>
</template>
