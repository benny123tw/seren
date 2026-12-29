import { onBeforeUnmount, onMounted, reactive, type ShallowRef } from 'vue'

export function sizeOf(el: Readonly<ShallowRef<HTMLElement | null>>) {
  const size = reactive({ w: 0, h: 0 })
  const look = () => Object.assign(size, { w: el.value!.clientWidth, h: el.value!.clientHeight })
  const watcher = new ResizeObserver(look)
  onMounted(() => (look(), watcher.observe(el.value!)))
  onBeforeUnmount(() => watcher.disconnect())
  return size
}
