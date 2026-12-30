<script setup lang="ts">
import { ref, h } from 'vue'
import 'katex/dist/katex.min.css'
import { renderBlocks, type Block } from './native'
const props = defineProps<{
  blocks: Block[]
  images: Record<string, string>
  interactive?: boolean
  answer?: string
}>()
const pick = ref('')
const Content = () =>
  h('div', { class: 'face' }, [
    renderBlocks(
      props.blocks,
      props.images,
      props.interactive ? pick : undefined,
      props.answer,
    ),
  ])
</script>
<template><Content /></template>
<style>
.face {
  font:
    17px/1.95 'Microsoft YaHei UI',
    sans-serif;
  color: #273c33;
  overflow-wrap: anywhere;
  user-select: text;
  white-space: pre-wrap;
}
.face p {
  margin: 8px 0 14px;
}
.face small,
.face figcaption {
  display: block;
  color: var(--muted);
  font-size: 13px;
}
.face small {
  letter-spacing: 0.04em;
  margin-bottom: 12px;
}
.face figure {
  text-align: center;
  margin: 16px 0;
}
.face img {
  max-width: 100%;
  height: auto;
  background: white;
  vertical-align: middle;
}
.face .option {
  display: flex;
  width: 100%;
  padding: 7px 12px;
  margin: 3px 0;
  justify-content: flex-start;
  text-align: left;
  border-radius: 10px;
  gap: 16px;
}
.face .option b {
  font-size: 14px;
  color: var(--accent);
}
.face .picked {
  background: var(--mist);
  box-shadow: inset 3px 0 var(--accent);
}
.face .option:disabled {
  opacity: 1;
  cursor: default;
}
.face .option.correct {
  outline: 1px solid #629576;
  background: #eaf3e2;
}
.face .option small {
  margin-left: auto;
  white-space: nowrap;
  color: var(--accent);
}
.face .option.compact {
  display: inline-flex;
  width: auto;
  margin-right: 8px;
  min-width: 56px;
  justify-content: center;
}
.face code {
  font:
    15px/1.65 Consolas,
    monospace;
}
.face pre,
.face table,
.face .katex-display {
  overflow: auto;
  white-space: pre;
  max-width: 100%;
}
.face pre {
  padding: 16px;
  background: #43584709;
  border-radius: 12px;
}
.face table {
  display: block;
  border-collapse: collapse;
  font-size: 15px;
  white-space: normal;
}
.face th,
.face td {
  border: 1px solid #526c5033;
  padding: 4px 10px;
}
.face .katex {
  font-size: 1.09em;
  white-space: normal;
}
.face mark {
  background: #e1edd5;
  color: var(--ink);
}
</style>
