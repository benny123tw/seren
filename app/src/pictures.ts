import { api, mac } from './api'
import { hangAll, toss } from './desk'
import { big, choose, chosen, list, notice, opened, page, picked, say, sorry } from './shelf'

const none = () => notice.value?.undo || say('先選一張圖')

/** Trashes what is chosen. In the big picture view the next picture takes its place. */
export async function trash() {
  const ids = chosen.value
  if (!ids.length) return none()
  const k = list.value.findIndex((t) => t.id === ids[0])
  const was = big.value
  const next = was && (page.value === 'library' || opened.value) && (list.value[k + 1] ?? list.value[k - 1])
  // Before it is done, so pressing again does not send the same pictures
  choose(next ? [next.id] : [])
  big.value = !!next
  const left = String(chosen.value)
  if ((await toss([{ keep: [], out: ids }])) || String(chosen.value) !== left) return
  choose(ids)
  big.value = was
}

export const each = () => (picked.value === null ? none() : hangAll(picked.value))
export const reveal = () => (picked.value === null ? none() : api.reveal(picked.value).catch(sorry))
export async function copy() {
  if (picked.value === null) return none()
  try {
    await api.copy(picked.value)
    say(mac ? '圖片拷貝好了' : '圖片複製好了')
  } catch (e) {
    sorry(e)
  }
}
