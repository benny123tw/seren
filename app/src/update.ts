import { listen } from '@tauri-apps/api/event'
import { shallowRef } from 'vue'
import { api, type Update } from './api'

/** null: not available in this build. */
export const update = shallowRef<Update | null>(null)

let ears: Promise<unknown> | undefined
let heard = 0
export async function watch() {
  await (ears ??= listen<Update>('update', (e) => (heard++, (update.value = e.payload))))
  const was = heard
  const u = await api.updateLook()
  // What was heard meanwhile is newer
  if (was === heard) update.value = u
}

const time = (t: number, now: number) => {
  const at = new Date(t)
  const days = Math.round((new Date(now).setHours(0, 0, 0, 0) - new Date(t).setHours(0, 0, 0, 0)) / 86_400_000)
  const clock = `${at.getHours()}`.padStart(2, '0') + ':' + `${at.getMinutes()}`.padStart(2, '0')
  return days > 1 ? `${at.getMonth() + 1} 月 ${at.getDate()} 日` : `${days === 1 ? '昨天' : '今天'} ${clock}`
}

const under = (u: Update) =>
  typeof u.step === 'object'
    ? `正在下載 ${u.found}，${u.step.getting}%`
    : u.step === 'installing'
      ? '正在安裝，馬上重新打開'
      : null

const held = {
  outside: '先把 Seren 搬進「應用程式」資料夾，才能更新',
  copy: 'macOS 用唯讀的複本打開 Seren，要自己裝',
}

/** How it stands, in the settings. */
export function stand(u: Update, now = Date.now()) {
  if (u.step === 'checking') return '正在檢查'
  const doing = under(u) ?? u.trouble?.message
  if (doing) return doing
  if (u.found) return `有新版 ${u.found}${u.stuck ? `。${held[u.stuck]}` : ''}`
  return u.checked ? `已經是最新版，${time(u.checked, now)} 檢查過` : '還沒檢查過有沒有新版'
}

/** The link behind it, to the page with what is new and the files. */
export const more = (u: Update | null) =>
  !u?.found || u.trouble || u.step !== 'rest' || u.stuck === 'outside'
    ? null
    : u.stuck
      ? '到 GitHub 下載'
      : '看看改了什麼'

/** What the button in the settings does. */
export const offer = (u: Update | null) => {
  const go = u?.found ? api.updateInstall : api.updateCheck
  const name = u?.trouble ? '再試一次' : u?.found ? '更新並重新打開' : '檢查'
  return { name, go, off: !u || u.step !== 'rest' || !!(u.found && u.stuck) }
}

/** The line in the popover, only when there is something to install. */
export const line = (u: Update | null) =>
  !u?.found || u.stuck ? null : (under(u) ?? (u.trouble ? '沒有更新成功，再試一次' : `更新到 ${u.found} 並重新打開`))
