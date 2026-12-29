declare module '*.vue' {
  import type { DefineComponent } from 'vue'
  const c: DefineComponent<object, object, unknown>
  export default c
}
interface Window {
  /** 只有自動檢查會設，用來在 mac 上看 Windows 的樣子。 */
  SEREN_OS?: 'mac' | 'win'
}
