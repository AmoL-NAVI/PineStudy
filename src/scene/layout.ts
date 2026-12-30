import type { Scene } from './renderer'

// CSS boxes can have fractional edges. Choose the scale in device pixels and
// align the image origin with the device grid so WebView need not interpolate.
export function fitModel(
  pack: Scene,
  r: Pick<DOMRect, 'width' | 'height' | 'left' | 'top'>,
  d: number,
  limit = 8,
) {
  const {
    width,
    height,
    scale,
    safe: [top, right, bottom, left],
    anchor: [ax, ay],
  } = pack
  const max = Math.min(
    limit,
    (r.width * d + 0.01) / (width + left + right),
    (r.height * d + 0.01) / (height + top + bottom),
  )
  const factor =
    Math.max(...scale.filter((x) => x <= max), 0) || Math.min(1, max)
  const offset = (
    origin: number,
    span: number,
    before: number,
    after: number,
    dim: number,
    anchor: number,
  ) => {
    const lo = before * factor,
      hi = span * d - (dim + after) * factor
    return (
      Math.round(origin * d + lo + Math.max(0, hi - lo) * anchor) / d - origin
    )
  }
  return {
    width: Math.round(width * factor) / d,
    height: Math.round(height * factor) / d,
    left: offset(r.left, r.width, left, right, width, ax),
    top: offset(r.top, r.height, top, bottom, height, ay),
  }
}
