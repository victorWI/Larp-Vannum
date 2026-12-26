// Shapes of the Larp-Vannum launcher commands (src-tauri/src/vannum.rs, save_import/extra.rs).

export interface ExtraBackup {
  name: string
  path: string
  /** Seconds since 1970. */
  created: number
  slots: number
  bytes: number
}

export interface VannumSwitch {
  key: string
  label: string
  about: string
  choices: [string, string][]
  live: boolean
  value: string
  chosen: boolean
}
