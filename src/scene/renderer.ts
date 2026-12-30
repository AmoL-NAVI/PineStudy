import { invoke } from '@tauri-apps/api/core'
export interface Scene {
  installed?: boolean
  schema: number
  sceneId: string
  sceneVersion: string
  name: string
  preview: string
  license: string
  credit: string
  width: number
  height: number
  anchor: number[]
  safe: number[]
  scale: number[]
  fallback: string
  sha256: string
  theme: Record<string, string>
  animation?: {
    file: string
    frames: number
    fps: number
    durationMs: number
    loop: boolean
    sha256: string
  }
}
export function validate(s: Scene): Scene {
  const a = s.animation
  if (
    s.schema !== 1 ||
    !/^[a-z][a-z0-9-]{0,47}$/.test(s.sceneId) ||
    !/^\d+\.\d+\.\d+$/.test(s.sceneVersion) ||
    !s.name ||
    !s.credit ||
    !s.license ||
    ![s.width, s.height].every(
      (v) => Number.isInteger(v) && v > 0 && v <= 1024,
    ) ||
    s.anchor.length !== 2 ||
    !s.anchor.every((x) => x >= 0 && x <= 1) ||
    s.safe.length !== 4 ||
    !s.safe.every((x) => Number.isInteger(x) && x >= 0 && x <= 128) ||
    !s.scale.length ||
    s.scale[0] !== 1 ||
    !s.scale.every(
      (x, i) =>
        Number.isInteger(x) &&
        x > 0 &&
        x <= 8 &&
        (i === 0 || x > s.scale[i - 1]),
    ) ||
    !['paper', 'mist', 'ink', 'accent'].every((k) =>
      /^#[a-f0-9]{6}$/i.test(s.theme[k]),
    ) ||
    s.fallback !== s.preview ||
    ![s.fallback, s.preview].every((f) => /^[\w-]+\.png$/.test(f)) ||
    !/^[a-f0-9]{64}$/.test(s.sha256) ||
    (a &&
      (!/^[\w-]+\.webp$/.test(a.file) ||
        !a.loop ||
        !Number.isInteger(a.frames) ||
        a.frames < 2 ||
        a.frames > 240 ||
        !Number.isInteger(a.fps) ||
        a.frames * s.width * s.height > 32 * 1024 * 1024 ||
        a.fps < 1 ||
        a.fps > 24 ||
        (a.frames * 1000) / a.fps !== a.durationMs ||
        !/^[a-f0-9]{64}$/.test(a.sha256)))
  )
    throw Error('场景包格式不受支持')
  return s
}
export function resource(s: Scene, file: string) {
  return '/scenes/' + s.sceneId + '/' + file
}
export interface SceneRenderer {
  start(): Promise<void>
  stop(): void
}
export interface PixMintRenderer extends SceneRenderer {
  setView(degrees: number): void
}
interface Decoder {
  tracks: { ready: Promise<void>; selectedTrack: { frameCount: number } }
  decode(options: { frameIndex: number }): Promise<{ image: VideoFrame }>
  close(): void
}
export class Playback implements SceneRenderer {
  private stopped = false
  private timer?: number
  private decoder?: Decoder
  private abort = new AbortController()
  private count = 0
  constructor(
    private canvas: HTMLCanvasElement,
    private pack: Scene,
    private play: boolean,
    private onMode: (mode: string) => void,
  ) {}
  stop() {
    this.stopped = true
    this.abort.abort()
    window.clearTimeout(this.timer)
    this.decoder?.close()
    this.decoder = undefined
  }
  private async data(file: string, hash: string) {
    let buf: ArrayBuffer
    if (this.pack.installed) {
      this.abort.signal.throwIfAborted()
      buf = await invoke<ArrayBuffer>('scene_asset', {
        id: this.pack.sceneId,
        motion: file === this.pack.animation?.file,
      })
    } else {
      const response = await fetch(resource(this.pack, file), {
        signal: this.abort.signal,
      })
      if (!response.ok) throw Error('读取资源失败')
      buf = await response.arrayBuffer()
    }
    this.abort.signal.throwIfAborted()
    if (buf.byteLength > 8 * 1024 * 1024) throw Error('文件过大')
    const raw = await crypto.subtle.digest('SHA-256', buf)
    const digest = [...new Uint8Array(raw)]
      .map((v) => v.toString(16).padStart(2, '0'))
      .join('')
    if (hash !== digest) throw Error('资源校验失败')
    return buf
  }
  private draw(frame: VideoFrame | ImageBitmap) {
    try {
      if (this.stopped) return
      const { width, height } = this.pack
      if (
        ('displayWidth' in frame ? frame.displayWidth : frame.width) !==
          width ||
        ('displayHeight' in frame ? frame.displayHeight : frame.height) !==
          height
      )
        throw Error('尺寸错误')
      const ctx = this.canvas.getContext('2d')!
      ctx.imageSmoothingEnabled = false
      ctx.clearRect(0, 0, width, height)
      ctx.drawImage(frame, 0, 0)
      this.canvas.dataset.frames = String(++this.count)
    } finally {
      frame.close()
    }
  }
  private async still(mode: string) {
    if (this.stopped) return
    this.decoder?.close()
    this.decoder = undefined
    try {
      const data = await this.data(this.pack.fallback, this.pack.sha256)
      if (this.stopped) return
      this.draw(
        await createImageBitmap(new Blob([data], { type: 'image/png' })),
      )
      if (!this.stopped) this.onMode(mode)
    } catch {
      if (!this.stopped) this.onMode('error')
    }
  }
  async start() {
    const anim = this.pack.animation
    if (!this.play || !anim) return this.still('still')
    try {
      const data = await this.data(anim.file, anim.sha256)
      if (this.stopped) return
      const DecoderClass = (
        window as unknown as {
          ImageDecoder: new (o: { data: ArrayBuffer; type: string }) => Decoder
        }
      ).ImageDecoder
      const decoder = (this.decoder = new DecoderClass({
        data,
        type: 'image/webp',
      }))
      await decoder.tracks.ready
      if (decoder.tracks.selectedTrack.frameCount !== anim.frames)
        throw Error('帧数不符')
      const start = performance.now()
      const tick = async () => {
        if (this.stopped) return
        const n = Math.floor(((performance.now() - start) * anim.fps) / 1000)
        try {
          this.draw(
            (await decoder.decode({ frameIndex: n % anim.frames })).image,
          )
          if (!this.stopped) {
            if (this.count === 1) this.onMode('playing')
            this.timer = window.setTimeout(
              tick,
              Math.max(
                1,
                Math.ceil(
                  start + ((n + 1) * 1000) / anim.fps - performance.now(),
                ),
              ),
            )
          }
        } catch {
          await this.still('fallback')
        }
      }
      await tick()
    } catch {
      await this.still('fallback')
    }
  }
}
