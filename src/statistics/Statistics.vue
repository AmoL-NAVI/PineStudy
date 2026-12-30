<script setup lang="ts">
import { computed } from 'vue'
import { span, type Session } from '../focus/session'
const props = defineProps<{ session: Session }>()
const stats = computed(() => props.session.state.value!.summary)
const dates = computed(() => {
  const last = Date.parse(stats.value.date + 'T00:00:00Z')
  return Array.from({ length: 365 }, (_, i) => {
    const d = new Date(last - (364 - i) * 86400000)
    const key = d.toISOString().slice(0, 10)
    const ms = stats.value.days[key] ?? 0
    return {
      key,
      ms,
      row: i ? undefined : ((d.getUTCDay() + 6) % 7) + 1,
      level:
        ms === 0
          ? 0
          : ms < 1500000
            ? 1
            : ms < 3600000
              ? 2
              : ms < 7200000
                ? 3
                : 4,
    }
  })
})
</script>
<template>
  <main class="page">
    <h1>学习统计</h1>
    <div class="totals">
      <div
        v-for="(ms, k) in {
          今日: stats.today,
          本周: stats.week,
          本月: stats.month,
        }"
        :key="k"
      >
        {{ k }}<strong>{{ span(ms) }}</strong>
      </div>
    </div>
    <h3>近一年专注记录</h3>
    <div class="heat">
      <i
        v-for="day in dates"
        :key="day.key"
        :title="day.key + ' · ' + span(day.ms)"
        :data-level="day.level"
        :style="{ gridRow: day.row }"
      />
    </div>
    <p class="caption">仅统计已结束的专注会话，休息时间不计入。</p>
    <h3>本月学科</h3>
    <div v-if="!stats.month" class="caption">本月还没有已结束的专注会话。</div>
    <div v-for="(ms, name) in stats.subjects" :key="name" class="line">
      {{ name }}<strong>{{ span(ms) }}</strong>
    </div>
  </main>
</template>
