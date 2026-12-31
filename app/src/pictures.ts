import { filing } from './albums'
import { api, mac, type Tile } from './api'
import { act, hang, hangAll, toss } from './desk'
import { big, choose, chosen, lift, list, many, notice, opened, page, picked, say, screens, sorry } from './shelf'

const none = () => notice.value?.undo || say(many.value.length ? '這個動作一次只能用在一張圖' : '先選一張圖')

/** On their way to the trash. Until they are there, `list` still has them. */
const going = new Set<number>()

/** Trashes what is chosen. In the big picture view the next picture takes its place. */
export async function trash() {
  if (!chosen.value.length) return none()
  // Left open, it would be about the next picture
  filing.value = false
  const ids = chosen.value.filter((id) => !going.has(id))
  if (!ids.length) return choose([])
  for (const id of ids) going.add(id)
  const k = list.value.findIndex((t) => t.id === ids[0])
  const stays = (t: Tile) => !going.has(t.id)
  const was = big.value
  const next =
    was &&
    (page.value === 'library' || opened.value) &&
    (list.value.slice(k + 1).find(stays) ?? list.value.slice(0, k).findLast(stays))
  const again = lift(next ? [next.id] : [])
  big.value = !!next
  const went = await toss([{ keep: [], out: ids }])
  for (const id of ids) going.delete(id)
  if (!went && again()) big.value = was
}

export function each() {
  const [id, [only, ...more]] = [picked.value, screens.value]
  if (id === null) return none()
  return only && !more.length ? hang(only.id, id) : hangAll(id)
}
export const reveal = () => (picked.value === null ? none() : api.reveal(picked.value).catch(sorry))
/** Takes its turn like every other action, so the picture copied last stays on the clipboard. */
export function copy() {
  const id = picked.value
  if (id === null) return none()
  return act(
    () => api.copy(id),
    () => (mac ? '圖片拷貝好了' : '圖片複製好了'),
    async () => {},
    () => false,
  )
}
