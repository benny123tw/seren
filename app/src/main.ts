import '@fontsource/lxgw-wenkai-tc/400.css'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { createApp } from 'vue'
import { mac } from './api'
import './style.css'

const root = document.documentElement
root.classList.add(mac ? 'mac' : 'win')
// 試看的面板是另一個視窗，用同一份網頁
const panel = getCurrentWindow().label === 'try'
if (panel) root.classList.add('panel')
const page = panel ? import('./Try.vue') : import('./App.vue')
page.then((m) => createApp(m.default).mount('#app'))
