import { invoke } from "@tauri-apps/api/core";

export type Invoke = <T>(command: string, args?: Record<string, unknown>) => Promise<T>;

export const invokeCommand: Invoke = (command, args) => invoke(command, args);
