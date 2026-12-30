import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { createHash } from 'node:crypto'
import { Playback, validate, type Scene } from '../src/scene/renderer'
import pine from '../src/scene/packs/lamplight.json'
import { scene, scenes } from '../src/scene/registry'
const asset = (s: Scene, file: string) =>
  readFileSync('public/scenes/' + s.sceneId + '/' + file)
test('bundle integrity, dimensions and 80 × 125 ms WebP', () => {
  const s = validate(pine)
  const png = asset(s, s.fallback)
  assert.equal(createHash('sha256').update(png).digest('hex'), s.sha256)
  assert.deepEqual(
    [png.readUInt32BE(16), png.readUInt32BE(20)],
    [s.width, s.height],
  )
  const buf = asset(pine, pine.animation.file)
  assert.equal(
    createHash('sha256').update(buf).digest('hex'),
    pine.animation.sha256,
  )
  const durations = []
  for (let i = 12; i + 8 < buf.length; ) {
    const n = buf.readUInt32LE(i + 4)
    if (buf.toString('ascii', i, i + 4) === 'ANMF')
      durations.push(buf.readUIntLE(i + 20, 3))
    i += 8 + n + (n % 2)
  }
  assert.deepEqual(durations, Array(80).fill(125))
})
test('retired builtin falls back while static imports remain valid', () => {
  assert.deepEqual(
    scenes.map((s) => s.sceneId),
    ['lamplight'],
  )
  assert.equal(scene('quiet').sceneId, 'lamplight')
  const { animation, ...base } = pine
  const still = validate({
    ...base,
    sceneId: 'static-fixture',
    name: 'Static fixture',
  })
  assert.equal(still.animation, undefined)
  assert.equal(still.sha256, pine.sha256)
})
test('invalid schema, path, size and remote resource rejected', () => {
  for (const patch of [
    { schema: 2 },
    { fallback: '../read.png' },
    { sceneId: 'a/b' },
    { width: 8192 },
    { animation: { ...pine.animation, file: 'https://host/file.webp' } },
  ])
    assert.throws(() => validate({ ...pine, ...patch }))
})
test('stop cancels scheduled work and ignores late frame', async () => {
  let closed = 0,
    draws = 0,
    freed = 0,
    cancelled = false
  let callback: () => Promise<void>
  let resolve: (value: unknown) => void
  const frame = {
    image: {
      displayWidth: 240,
      displayHeight: 192,
      close() {
        freed++
      },
    },
  }
  class Decoder {
    tracks = { ready: Promise.resolve(), selectedTrack: { frameCount: 80 } }
    i = 0
    decode() {
      return ++this.i === 1
        ? Promise.resolve(frame)
        : new Promise((r) => {
            resolve = r
          })
    }
    close() {
      closed++
    }
  }
  const stub = {
    ImageDecoder: Decoder,
    clearTimeout() {
      cancelled = true
    },
    setTimeout(fn: typeof callback) {
      callback = fn
      return 1
    },
  }
  const canvas = {
    dataset: {},
    getContext() {
      return {
        clearRect() {},
        drawImage() {
          draws++
        },
      }
    },
  }
  const original = globalThis.fetch
  Object.assign(globalThis, {
    window: stub,
    fetch: async () =>
      new Response(new Uint8Array(asset(pine, pine.animation.file))),
  })
  try {
    const player = new Playback(
      canvas as unknown as HTMLCanvasElement,
      pine,
      true,
      () => {},
    )
    await player.start()
    assert.equal(draws, 1)
    const pending = callback!()
    player.stop()
    resolve!(frame)
    await pending
    assert.deepEqual([draws, freed, closed, cancelled], [1, 2, 1, true])
  } finally {
    globalThis.fetch = original
    Reflect.deleteProperty(globalThis, 'window')
  }
})

import { fitModel } from '../src/scene/layout'
test('integer scale and device-pixel origin with fractional DPI, bounds and margins', () => {
  const r = { width: 500, height: 400, left: 10.35, top: 7.625 }
  for (const d of [1, 1.25, 1.5, 1.75, 2]) {
    const b = fitModel(pine, r, d)
    const scale = (b.width * d) / 240
    assert.ok([2, 3].includes(scale))
    assert.equal(b.height * d, 192 * scale)
    const x = (r.left + b.left) * d
    assert.ok(Math.abs(x - Math.round(x)) < 1e-8)
    assert.equal(fitModel(pine, r, d, 1).width * d, 240)
  }
  const b = fitModel({ ...pine, safe: [8, 12, 8, 12] }, r, 1)
  assert.equal(b.width, 240)
  assert.equal(Math.round(b.top + b.height), 392)
  const small = fitModel(pine, { ...r, width: 120, height: 120 }, 1)
  assert.deepEqual([small.width, small.height], [120, 96])
})
test('version 1 disallows fractional scales, unordered presets and unverified previews', () => {
  for (const patch of [
    { scale: [1, 1.5] },
    { scale: [1, 3, 2] },
    { scale: [2] },
    { preview: 'other.png' },
    { safe: [0, 0, 300, 0] },
  ]) {
    assert.throws(() => validate({ ...pine, ...patch }))
  }
})
test('unmount during file read never starts a decoder or touches the canvas', async () => {
  let resolve!: (b: Response) => void
  const original = globalThis.fetch
  const previous = globalThis.window
  const modes: string[] = []
  Object.assign(globalThis, {
    window: { clearTimeout() {} },
    fetch: () => new Promise<Response>((r) => (resolve = r)),
  })
  try {
    const renderer = new Playback({} as HTMLCanvasElement, pine, true, (m) =>
      modes.push(m),
    )
    const start = renderer.start()
    renderer.stop()
    resolve(new Response(new Uint8Array(asset(pine, pine.animation.file))))
    await start
    assert.deepEqual(modes, [])
  } finally {
    globalThis.fetch = original
    if (previous) globalThis.window = previous
    else Reflect.deleteProperty(globalThis, 'window')
  }
})
