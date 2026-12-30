import { test } from 'node:test'
import assert from 'node:assert/strict'
import { createSSRApp, h } from 'vue'
import { renderToString } from 'vue/server-renderer'
import { renderBlocks, type Block } from '../src/memory/native'
const html = (
  blocks: Block[],
  answer?: string,
  images: Record<string, string> = {},
) =>
  renderToString(
    createSSRApp({
      render: () =>
        h('div', [renderBlocks(blocks, images, { value: 'B' }, answer)]),
    }),
  )
const text = (s: string): Block => ({ type: 'text', text: s })
test('native nodes render only approved groups and bound local images', async () => {
  const tree: Block[] = [
    {
      type: 'group',
      tag: 'script',
      rows: 1,
      cols: 1,
      children: [text('<iframe onload="steal()">')],
    },
    ...['remote', '__proto__', 'local'].map((name) => ({
      type: 'image' as const,
      media: { digest: '0'.repeat(64), name },
    })),
  ]
  const out = await html(tree, undefined, {
    remote: 'https://example.invalid/x',
    local: 'data:image/png;base64,abcd',
  })
  assert.doesNotMatch(out, /<script|<iframe|https:|file:/)
  assert.match(out, /&lt;iframe/)
  assert.equal(out.match(/<img/g)?.length, 1)
  assert.equal(out.match(/不可用/g)?.length, 2)
})
test('choice picking is local and only highlights the key after reveal', async () => {
  const blocks: Block[] = ['A', 'B'].map((label) => ({
    type: 'option',
    label,
    children: [text(label + '. name')],
  }))
  const front = await html(blocks)
  assert.match(front, /picked/)
  assert.doesNotMatch(front, /correct|参考答案/)
  const back = await html(blocks, 'A')
  assert.match(back, /correct/)
  assert.match(back, /参考答案/)
  assert.equal(back.match(/disabled/g)?.length, 2)
})
test('native formulas use local KaTeX and code is always text', async () => {
  const s = await html([
    { type: 'code', display: true, text: '<script>x</script> $x$' },
    { type: 'formula', display: false, text: 'a^2' },
    {
      type: 'formula',
      display: true,
      text: '\\includegraphics{https://example.invalid/a.jpg}',
    },
  ])
  assert.match(s, /katex/)
  assert.match(s, /&lt;script&gt;/)
  assert.doesNotMatch(s, /<img|<script|src=|href=/)
})
test('cloze content preserves mark and never reparses source HTML', async () => {
  const s = await html([
    text('春'),
    {
      type: 'group',
      tag: 'mark',
      rows: 1,
      cols: 1,
      children: [text('夏 <b>')],
    },
    text('秋冬'),
  ])
  assert.match(s, /<mark>夏 &lt;b&gt;<\/mark>/)
})
