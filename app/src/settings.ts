import { getCurrentWindow } from '@tauri-apps/api/window'
import { ref } from 'vue'
import { api, type Folder } from './api'
import { act, lookSettings, undo } from './desk'
import { folders, load } from './shelf'

export const WIDTHS = [0, 1920, 2560, 3840]
export const rule = (width: number) => (width ? `只收寬度 ${width.toLocaleString()} 以上的圖` : '有新圖就加進來')

/** null: not available in this build. */
export const login = ref<boolean | null>(null)
const lookLogin = async () => (login.value = await api.loginOn())
const lookFolders = async () => (folders.value = await api.folders())
export const look = async () => void (await Promise.all([lookFolders(), lookSettings(), lookLogin()]))

// On a Mac the settings are a separate window, which does not need the whole photo wall
const after = () => (getCurrentWindow().label === 'settings' ? look() : load())
export const back = () => undo(after)

const nameOf = (f: Folder) => f.path.split(/[\\/]/).pop() || f.path
const still = (n: number) => `${n.toLocaleString()} 張圖從圖庫拿掉了，檔案還在原處`

export const drop = (f: Folder) =>
  act(
    () => api.forget({ folder: f.id }),
    (n) => `移除了「${nameOf(f)}」${n ? `，${still(n)}` : ''}`,
    after,
  )
export const narrow = (f: Folder, width: number) =>
  act(
    () => api.narrow(f.id, width),
    (n) => (n ? still(n) : '改好了'),
    after,
  )
export const setLogin = (on: boolean) =>
  act(
    () => api.loginSet(on),
    undefined,
    async () => void (await lookLogin()),
  )
