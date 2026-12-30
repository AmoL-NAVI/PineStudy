import { shallowReactive, ref } from 'vue'
import { validate, type Scene } from './renderer'
import pine from './packs/lamplight.json'
export const scenes = shallowReactive<Scene[]>([validate(pine)])
export const skipped = ref(0)
const failed = new Set<string>()
export function register(s: Scene) {
  if (
    s.sceneId !== 'quiet' &&
    !failed.has(s.sceneId) &&
    !scenes.some((v) => v.sceneId === s.sceneId)
  )
    scenes.push(validate({ ...s, installed: true }))
}
export function unavailable(pack: Scene) {
  if (!pack.installed || failed.has(pack.sceneId)) return
  failed.add(pack.sceneId)
  const index = scenes.findIndex((s) => s.sceneId === pack.sceneId)
  if (index >= 0) scenes.splice(index, 1)
  skipped.value++
}
export function scene(id: string) {
  return scenes.find((s) => s.sceneId === id) ?? scenes[0]
}
