import { h, type VNodeChild } from 'vue'
import katex from 'katex'

export type Kind = 'qa' | 'cloze' | 'choice'
export const labels: Record<Kind, string> = {
  qa: '问答',
  cloze: '填空',
  choice: '单选',
}
export type Draft = {
  kind: Kind
  front: string
  back: string
  key: string
  gap: number
  example?: string | null
}
export type MediaRef = { name: string; digest: string }
export type Block =
  | { type: 'text'; text: string }
  | { type: 'formula' | 'code'; text: string; display: boolean }
  | { type: 'image'; media: MediaRef }
  | { type: 'option'; label: string; children: Block[] }
  | {
      type: 'group'
      tag: string
      cols: number
      rows: number
      children: Block[]
    }
export type NativeCard = {
  version: 1
  id: string
  note: string
  ordinal: number
  draft: Draft
  front: Block[]
  back: Block[]
  issue: string
  trace: string
  edited: boolean
}
export type Rendered = { native: NativeCard; images: Record<string, string> }

const allowed = new Set(
  'p br hr div small strong em b i u s sub sup section article blockquote mark h1 h2 h3 h4 pre code ul ol li dl dt dd table thead tbody tfoot th tr td figure figcaption ruby rt rp'.split(
    ' ',
  ),
)
export function renderBlocks(
  blocks: Block[],
  images: Record<string, string>,
  pick?: { value: string },
  answer?: string,
) {
  let count = 0
  function walk(b: Block, depth: number): VNodeChild {
    if (++count > 32000 || depth > 42) throw Error('卡片层级超限')
    switch (b.type) {
      case 'text':
        return b.text
      case 'formula': {
        try {
          if (b.text.length > 4096) throw Error()
          const markup = katex.renderToString(b.text, {
            trust: false,
            maxExpand: 300,
            maxSize: 12,
            throwOnError: true,
            strict: 'ignore',
            output: 'html',
            displayMode: b.display,
          })
          return h('span', { innerHTML: markup })
        } catch {
          return h('code', { title: '不支持此公式，显示原文' }, b.text)
        }
      }
      case 'code':
        return b.display ? h('pre', h('code', b.text)) : h('code', b.text)
      case 'image': {
        const name = b.media.name
        const data = Object.hasOwn(images, name) ? images[name] : ''
        return /^data:image\/(png|jpeg|svg\+xml);base64,/.test(data)
          ? h('img', {
              src: data,
              alt: '题图',
              title: name,
              onError: (ev: Event) => {
                ;(ev.target as HTMLImageElement).alt =
                  '题图加载失败，请核对原卡'
              },
            })
          : h('small', '[图片不可用]')
      }
      case 'option': {
        const selected = pick?.value === b.label
        const correct = answer === b.label
        return h(
          'button',
          {
            class: [
              'option',
              {
                picked: selected,
                correct,
                compact:
                  b.children.length === 1 &&
                  b.children[0].type === 'text' &&
                  b.children[0].text === b.label,
              },
            ],
            'aria-pressed': selected,
            disabled: !pick || !!answer,
            onClick: () => {
              if (pick && !answer) pick.value = selected ? '' : b.label
            },
          },
          [
            ...b.children.map((n) => walk(n, depth + 1)),
            correct ? h('small', '参考答案') : null,
          ],
        )
      }
      case 'group': {
        const tag = allowed.has(b.tag) ? b.tag : 'span'
        if (tag === 'br' || tag === 'hr') return h(tag)
        const attrs =
          tag === 'td' || tag === 'th'
            ? {
                colspan: Math.min(64, Math.max(1, b.cols)),
                rowspan: Math.min(64, Math.max(1, b.rows)),
              }
            : {}
        return h(
          tag,
          attrs,
          b.children.map((n) => walk(n, depth + 1)),
        )
      }
    }
  }
  try {
    return blocks.map((b) => walk(b, 0))
  } catch {
    return h('small', '无法显示，请在浏览卡片中检查原始字段')
  }
}
