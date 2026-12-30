import {
  fsrs,
  createEmptyCard,
  FSRSVersion,
  type Grade,
  type CardInput,
} from 'ts-fsrs'
export interface StudyCard {
  id: number
  revision: number
  memory: CardInput | null
  due: number
  deck: string
}
export function schedule<T extends string | number>(
  input: Pick<StudyCard, 'revision' | 'memory'> & { id: T },
  rating: Grade,
  retention: number,
  at = new Date(),
) {
  if (FSRSVersion !== 'v5.4.2 using FSRS-6.0') throw Error('请核对调度版本')
  const scheduler = fsrs({ request_retention: retention, enable_fuzz: false })
  const { card, log } = scheduler.next(
    input.memory ?? createEmptyCard(at),
    at,
    rating,
  )
  return {
    card_id: input.id,
    revision: input.revision,
    algorithm: 'ts-fsrs@5.4.2 / FSRS-6.0',
    retention,
    card,
    log,
  }
}
