// Thin typed wrapper over the Tauri commands in app/src-tauri/src/lib.rs.
import { invoke } from '@tauri-apps/api/core'
import type { StaffRole, StaffLayout, SystemChoice } from './staves'

/** A picked file's bytes as an IPC body. Tauri on Android passes only JSON,
 *  so there the bytes go as base64 (`{data}`); the backend accepts both. */
async function fileBody(f: File): Promise<Uint8Array | { data: string }> {
  const bytes = new Uint8Array(await f.arrayBuffer())
  if (!/Android/.test(navigator.userAgent)) return bytes
  let bin = ''
  for (let i = 0; i < bytes.length; i += 0x8000) bin += String.fromCharCode(...bytes.subarray(i, i + 0x8000))
  return { data: btoa(bin) }
}

/** COND-25: a newer ConductorBird, offered to the user. */
export interface UpdateOffer {
  version: string
  current: string
  notes: string
}

/** COND-19: what an older library sync copied out, and what was replaced. */
export interface Exposure {
  paths: string[]
  p2p_reset: boolean
  key_replaced: boolean
  choirs_done: string[]
  folder_choirs: string[]
}

export interface ScoreEntry {
  /** Score id "<dir>:<stem>" (0 = bundled demo, 1 = your library). */
  file: string
  title: string
  /** Has MusicXML, so it plays. */
  playable: boolean
  /** Has the original PDF. */
  pdf: boolean
  /** Imported by you (can be removed). */
  user: boolean
}

/** COND-22: a bar whose notes do not add up (durations in divisions). */
export interface BarProblem {
  part: number
  measure: number
  number: string
  voice: string
  staff: number
  have: number
  want: number
}

/** LIB-10: a bar that note reading may have got wrong. */
export interface BarToCheck {
  measure: number
  number: string
  /** The parts in doubt, from 0. */
  parts: number[]
  /** The staves in doubt, from 0 at the top of the score. */
  staves: number[]
}

export interface ChannelInfo {
  label: string
  role: string
  number?: number
  program: number
  /** PLAY-09: what it plays as without an own choice. */
  default_program?: number
  instrument: string
  pan: number
}

export interface Opened {
  title: string
  musicxml: string
  channels: ChannelInfo[]
  voice_choir?: string
  /** [start seconds, written measure index] per played measure */
  measures: [number, number][]
  duration: number
  choir: 'male' | 'female' | 'mixed' | 'auto'
  sample_rate: number
  /** Original PDF file name, served over the cantor:// scheme. */
  pdf_url: string | null
  /** Written measure -> box on the PDF page, when the map matches. */
  measure_boxes: { page: number; x: number; y: number; w: number; h: number }[] | null
  /** Has transposing instruments: offer the concert pitch toggle. */
  has_transposing: boolean
  /** PERF-04: the score's backing track, if any. */
  track: TrackInfo | null
  /** PERF-04: a song from Apple Music that came with a set and waits for the singer's yes. */
  offered_song?: NonNullable<TrackInfo['apple']> | null
}

export interface Status {
  playing: boolean
  position: number
  duration: number
  tempo: number
  /** PERF-04: position on the backing track. */
  track_position: number | null
  /** PERF-04: pages of turn markers that fired since the last poll. */
  turns: number[]
}

/** PERF-04 backing track settings. */
export interface TrackInfo {
  offset_sec: number
  markers: [number, number][]
  duration_sec: number
  /** PERF-04: bar marks `(played bar index, track second)`; with them the score follows the recording. */
  anchors?: [number, number][]
  /** PERF-04: a song from Apple Music is the recording (iPhone and iPad). */
  apple?: { store_id: string; title: string; artist: string; album?: string; duration_sec: number } | null
}

export interface Strip {
  volume_db: number
  mute: boolean
  solo: boolean
}

export interface Metadata {
  title: string
  composer: string
  arranger: string
  key: string
  tempo: number | null
  genre: string
  tags: string[]
  rating: number | null
  difficulty: number | null
  part_names: string[]
}

export type SetItem =
  /** SET-05: `note` ("start at bar 9", "skip verse 2"). */
  | { kind: 'score'; score: string; start_page: number | null; note?: string }
  | { kind: 'placeholder'; title: string }

export interface Setlist {
  id: string
  name: string
  items: SetItem[]
  /** SET-03: the director's instructions for the set. */
  instructions?: string
  /** COND-01: the conductor's rehearsal notes. */
  rehearsal?: RehearsalNote[]
  /** COND-02: set by a verified conductor (ChoirBird shows conductor content only then). */
  origin?: SetOrigin | null
}

/** COND-01: one rehearsal note (`date` YYYY-MM-DD, SET-03 markup in `text`). */
export interface RehearsalNote {
  id: string
  date: string
  title: string
  text: string
  score?: string | null
  parts?: string[]
}

export interface SetOrigin {
  choir_id: string
  choir_name: string
  conductor_name: string
  set_id: string
  version: number
}

export interface Membership {
  choir_id: string
  choir_name: string
  conductor_name: string
  name: string
  part: string
  server: string
  folder: string | null
  sets: number
  /** COND-07: the conductor key's check code ("K7QM-2XPA"). */
  fingerprint: string
}

export interface ChoirSyncReport {
  imported: string[]
  errors: string[]
  setlists: string[]
  /** COND-21: setlists the conductor removed (scores stay). */
  removed: string[]
  /** COND-21: "old → new" for setlists the conductor renamed. */
  renamed: string[]
}

export interface ConductorChoir {
  choir_id: string
  name: string
  folder: string | null
  /** COND-07: no server, shared only through the folder. */
  local: boolean
}

/** COND-12: ConductorBird's settings. */
export interface ConductorSettings {
  /** COND-10: seconds per rehearsal code: 30, 60 or 180. */
  code_step: number
  /** COND-11: show the room QR code that lets singers join. */
  qr_join: boolean
  /** COND-21: deleting a published setlist: ask, also remove from the choir's devices, or keep there. */
  on_delete: 'ask' | 'remove' | 'keep'
  /** COND-22: the note editor's keys. */
  keymap: 'musescore' | 'sibelius' | 'dorico' | 'finale'
}

/** COND-05/10/11: what the rehearsal screen shows. */
export interface RoomCode {
  code: string
  seconds_left: number
  step: number
  pass_url: string | null
  qr_svg: string | null
}

export interface ConductorInfo {
  registered: boolean
  server: string
  name: string
  email: string
  public_key: string
  fingerprint: string
  default_server: string
  choirs: ConductorChoir[]
  /** COND-16: the account's owner email, and this Mac's role on it. */
  account_email: string
  role: 'owner' | 'admin'
}

/** COND-16: one signed-in Mac of the account. */
export interface ConductorDevice {
  device_id: string
  name: string
  email: string
  created: string
  last_seen: string
  current: boolean
}

/** COND-16: seats (null = no limit) and score admins of the account. */
export interface ConductorSeats {
  owner: string
  role: 'owner' | 'admin'
  seats: number | null
  used: number
  admins: { email: string; added: string; devices: number }[]
}

/** COND-23: one person in the conductor's member register. */
export interface Person {
  id: string
  choir: string
  name: string
  part: string
  phone: string
  email: string
  street: string
  postcode: string
  city: string
  birthday: string
  since: string
  status: 'active' | 'leave' | 'former'
  notes: string
  member_id: string
  /** COND-23: the groups (board, committees ...) and the role in each. */
  groups: Membership[]
  updated: number
}

/** COND-23: a person's place in a group; `role` '' is a plain member. */
export interface Membership {
  group: string
  role: string
}

/** COND-23: a grouping besides the voice part (board, party committee ...), with its own roles. */
export interface Group {
  id: string
  choir: string
  name: string
  roles: string[]
  updated: number
}

export interface RegisterImport {
  added: number
  duplicates: number
  nameless: number
  unknown: string[]
  /** Impossible dates, moved into the notes as written. */
  bad_dates?: number
}

export interface Roster {
  members: { member_id: string; name: string; part: string; device_name: string; joined: string; revoked: boolean; via?: string | null }[]
  invites: { invite_id: string; name: string; part: string; email: string; method: string; expires: string; used: boolean; locked: boolean }[]
}

/** SET-03: who sings what ("Anna" -> "Soprano"). */
export interface PartHint {
  who: string
  part: string
}

/** SET-03/04: a score's instructions, hints, the member and practice tracks. */
export interface InstructionsData {
  text: string
  parts: PartHint[]
  member: string
  member_part: string | null
  practice: { part: string; url: string }[]
  /** COND-01: the set's notes for this score and whole-set notes, newest first. */
  notes?: RehearsalNote[]
}

export interface Preset {
  name: string
  strips: Strip[]
}

export interface ScoreSettings {
  my_part: number | null
  strips: Strip[]
  tempo_percent: number
  view: 'pdf' | 'notation'
  choir: 'auto' | 'male' | 'female' | 'mixed'
  presets: Preset[]
  transpose: number
  hidden_parts: number[]
  concert_pitch: boolean
  programs?: (number | null)[]
  voice_set?: string | null
}

export function emptyMetadata(title = ''): Metadata {
  return { title, composer: '', arranger: '', key: '', tempo: null, genre: '', tags: [], rating: null, difficulty: null, part_names: [] }
}

export const api = {
  // COND: edition, choir membership (ChoirBird) and ConductorBird.
  edition: () => invoke<'choir' | 'conductor'>('edition'),
  choirMemberships: () => invoke<Membership[]>('choir_memberships'),
  /** COND-05: the `choirbird://join` link the app was opened with, once. */
  choirPendingLink: () => invoke<string | null>('choir_pending_link'),
  choirJoin: (link: string, secret: string, deviceName: string) =>
    invoke<Membership>('choir_join', { link, secret, deviceName }),
  choirLeave: (choir: string) => invoke<void>('choir_leave', { choir }),
  choirSetFolder: (choir: string, folder: string | null) => invoke<void>('choir_set_folder', { choir, folder }),
  choirSync: () => invoke<ChoirSyncReport>('choir_sync'),
  /** COND-19: the one-time report after leaked keys were replaced. */
  exposureTake: () => invoke<Exposure | null>('exposure_take'),
  /** COND-25: ConductorBird for Mac updates itself, after asking. */
  updateEnabled: () => invoke<boolean>('update_enabled'),
  updateCheck: (manual: boolean, lang: string) => invoke<UpdateOffer | null>('update_check', { manual, lang }),
  updateSkip: (version: string) => invoke<void>('update_skip', { version }),
  updateInstall: () => invoke<void>('update_install'),
  conductorInfo: () => invoke<ConductorInfo>('conductor_info'),
  conductorRegister: (server: string, code: string, name: string, email: string) =>
    invoke<ConductorInfo>('conductor_register', { server, code, name, email }),
  /** COND-16: mail a sign-in link and code (bound to this Mac). */
  conductorSignInStart: (server: string, email: string, lang: string) =>
    invoke<void>('conductor_sign_in_start', { server, email, lang }),
  /** COND-16: finish with the 6-digit code from the mail. */
  conductorSignInCode: (server: string, email: string, code: string) =>
    invoke<ConductorInfo>('conductor_sign_in_finish', { server, token: '', email, code }),
  /** COND-16: finish with a conductorbird://signin link. */
  conductorSignInLink: (link: string) => invoke<ConductorInfo>('conductor_sign_in_link', { link }),
  /** COND-16: sign this Mac out; false when the server could not be told. */
  conductorSignOut: () => invoke<boolean>('conductor_sign_out'),
  conductorDevices: () => invoke<ConductorDevice[]>('conductor_devices'),
  conductorRevokeDevice: (device: string) => invoke<void>('conductor_revoke_device', { device }),
  conductorSeats: () => invoke<ConductorSeats>('conductor_seats'),
  conductorAddAdmin: (email: string) => invoke<ConductorSeats>('conductor_add_admin', { email }),
  conductorRemoveAdmin: (email: string) => invoke<ConductorSeats>('conductor_remove_admin', { email }),
  /** COND-09: a conductor plan for the email (simulated purchase for now). */
  conductorPurchase: (server: string, email: string) =>
    invoke<{ plan: string; source: string; expires: number | null }>('conductor_purchase', { server, email }),
  /** COND-09: the connected conductor's plan (plan null = connected by code).
   *  COND-14: source 'trial'; COND-15: 'stripe' with period, Stripe status,
   *  cancel_at_period_end and manage (the billing portal works). */
  conductorPlan: () =>
    invoke<{
      email: string | null
      plan: string | null
      source: string
      expires: number | null
      period?: 'monthly' | 'yearly' | null
      status?: string | null
      cancel_at_period_end?: boolean
      manage?: boolean
      /** COND-17: end of the 30-day grace while it runs; offer: 25% back, once. */
      grace_until?: number | null
      offer?: boolean
      simulation?: boolean
      signed_in_as?: string | null
      role?: 'owner' | 'admin' | null
    }>('conductor_plan'),
  /** COND-15: a fresh Stripe Checkout URL (Managed Payments) for the plan. */
  conductorCheckout: (period: 'monthly' | 'yearly', email: string) => invoke<string>('conductor_checkout', { period, email }),
  /** COND-15: a Stripe customer portal URL for the subscription. */
  conductorBillingPortal: () => invoke<string>('conductor_billing_portal'),
  /** COND-17: 'offer' keeps the plan with 25% back; 'cancel' ends it. */
  conductorCancel: (choice: 'offer' | 'cancel') =>
    invoke<{ ok: boolean; kept?: boolean; ended?: boolean; ends?: number | null }>('conductor_cancel', { choice }),
  /** COND-19: move folder choirs (and their key) to another computer. */
  conductorTransferCode: () => invoke<string>('conductor_transfer_code'),
  conductorTakeTransfer: (code: string) => invoke<number>('conductor_take_transfer', { code }),
  /** COND-15: open an https Stripe / Link page in the browser. */
  openUrl: (url: string) => invoke<void>('open_url', { url }),
  conductorCreateChoir: (name: string) => invoke<ConductorChoir>('conductor_create_choir', { name }),
  conductorSetName: (name: string) => invoke<ConductorInfo>('conductor_set_name', { name }),
  conductorCreateLocalChoir: (name: string, folder: string) =>
    invoke<ConductorChoir>('conductor_create_local_choir', { name, folder }),
  /** COND-07: the system folder picker (iOS); a folder token or null. */
  choirPickFolder: () => invoke<string | null>('choir_pick_folder'),
  choirJoinFolder: (folder: string, name: string, part: string) =>
    invoke<Membership>('choir_join_folder', { folder, name, part }),
  conductorRehearsalCode: (choir: string) => invoke<RoomCode>('conductor_rehearsal_code', { choir }),
  /** COND-13: delete a choir (server choirs at the clearinghouse too). */
  conductorDeleteChoir: (choir: string) => invoke<ConductorInfo>('conductor_delete_choir', { choir }),
  conductorSettings: () => invoke<ConductorSettings>('conductor_settings'),
  conductorSaveSettings: (settings: ConductorSettings) => invoke<ConductorSettings>('conductor_save_settings', { settings }),
  /** COND-11: a scanned room QR code (server and pass), or null. */
  choirParsePass: (link: string) => invoke<{ server: string; pass: string } | null>('choir_parse_pass', { link }),
  choirPassJoin: (link: string, name: string, part: string, deviceName: string) =>
    invoke<Membership>('choir_pass_join', { link, name, part, deviceName }),
  conductorRoster: (choir: string) => invoke<Roster>('conductor_roster', { choir }),
  /** COND-23: the member register (ConductorBird; only on the conductor's computers). */
  registerList: () => invoke<Person[]>('register_list'),
  registerSave: (person: Person) => invoke<Person>('register_save', { person }),
  registerDelete: (id: string) => invoke<void>('register_delete', { id }),
  registerImport: (choir: string, path: string | null = null) => invoke<RegisterImport | null>('register_import', { choir, path }),
  registerExport: (choir: string, lang: string, path: string | null = null) => invoke<string | null>('register_export', { choir, lang, path }),
  registerMailto: (ids: string[]) => invoke<string>('register_mailto', { ids }),
  /** COND-23: save the import template (.xlsx, or .csv by the name chosen). */
  registerTemplate: (lang: string, path: string | null = null) => invoke<string | null>('register_template', { lang, path }),
  /** COND-23: put the choir's ChoirBird members into the register. */
  registerGroups: () => invoke<Group[]>('register_groups'),
  /** COND-23: a person in a window of their own ('' id: a new person in `choir`). */
  registerOpenWindow: (id: string, choir: string, title: string) => invoke<void>('register_open_window', { id, choir, title }),
  /** COND-23: close this person window. */
  registerCloseWindow: () => invoke<void>('register_close_window'),
  registerWindowTitle: (title: string) => invoke<void>('register_window_title', { title }),
  registerSaveGroup: (group: Group) => invoke<Group>('register_save_group', { group }),
  registerDeleteGroup: (id: string) => invoke<number>('register_delete_group', { id }),
  registerAddSuggestedGroups: (choir: string, lang: string) => invoke<Group[]>('register_add_suggested_groups', { choir, lang }),
  registerFromApp: (choir: string) => invoke<{ added: number; linked: number }>('register_from_app', { choir }),
  conductorSuggestPassword: () => invoke<string>('conductor_suggest_password'),
  conductorInvite: (choir: string, name: string, part: string, email: string, method: 'password' | 'code', password: string | null, swedish: boolean) =>
    invoke<{ invite_id: string; code: string; link: string; expires: string; mailto: string }>('conductor_invite', { choir, name, part, email, method, password, swedish }),
  conductorRevoke: (choir: string, member: string) => invoke<void>('conductor_revoke', { choir, member }),
  conductorDeleteInvite: (choir: string, invite: string) => invoke<void>('conductor_delete_invite', { choir, invite }),
  conductorSetFolder: (choir: string, folder: string | null) => invoke<void>('conductor_set_folder', { choir, folder }),
  /** COND-21: was this setlist published to a choir? */
  conductorIsPublished: (setlist: string) => invoke<boolean>('conductor_is_published', { setlist }),
  /** COND-21: the members' copies follow a rename. */
  conductorSetRenamed: (setlist: string, oldName: string) => invoke<boolean>('conductor_set_renamed', { setlist, oldName }),
  /** COND-21: remove a published setlist from the choir's devices. */
  conductorUnpublish: (setlist: string) => invoke<boolean>('conductor_unpublish', { setlist }),
  conductorPublish: (setlist: string, choir: string) =>
    invoke<{ set_id: string; version: number; uploaded: boolean; folder_file: string | null }>('conductor_publish', { setlist, choir }),
  listScores: () => invoke<ScoreEntry[]>('list_scores'),
  openScore: (file: string, choir?: string, transpose?: number, concert?: boolean) =>
    invoke<Opened>('open_score', { file, choir, transpose, concert }),
  libraryData: () => invoke<{ metadata: Record<string, Metadata>; setlists: Setlist[]; home?: HomeView; hints?: string[] }>('library_data'),
  /** First run: remember that a one-time hint was dismissed. */
  markHintSeen: (id: string) => invoke<void>('mark_hint_seen', { id }),
  forgetHints: (ids: string[]) => invoke<void>('forget_hints', { ids }),
  /** LIB-10: read the notes of a PDF-only score on the device (background). */
  convertScore: (file: string) => invoke<void>('convert_score', { file }),
  /** LIB-13: the staves as recognised and the layout chosen so far. */
  staffLayout: (file: string) =>
    invoke<StaffLayout>('staff_layout', { file }),
  setStaffLayout: (file: string, preset: string, roles: StaffRole[]) => invoke<void>('set_staff_layout', { file, preset, roles }),
  /** LIB-14: the choices per system (empty: as the whole score). */
  setArrangement: (file: string, choices: SystemChoice[]) => invoke<void>('set_arrangement', { file, choices }),
  /** LIB-10: [recognition in this build, ids being converted]. */
  convertStatus: () => invoke<[boolean, string[]] | null>('convert_status'),
  setUiLang: (lang: string) => invoke<void>('set_ui_lang', { lang }),
  /** PLAY-09: instruments and voice sets. */
  instruments: () => invoke<[number, string][]>('instruments'),
  setInstrument: (file: string, index: number, program: number | null) => invoke<number | null>('set_instrument', { file, index, program }),
  voiceSets: () => invoke<{ sets: VoiceSet[]; defaults: Record<string, string> }>('voice_sets'),
  applyVoiceSet: (id: string, file: string | null, defaultFor?: string) =>
    invoke<void>('apply_voice_set', { id, file, defaultFor: defaultFor ?? null }),
  saveVoiceSet: (set: VoiceSet) => invoke<string>('save_voice_set', { set }),
  removeVoiceSet: (id: string) => invoke<void>('remove_voice_set', { id }),
  /** LIB-05: MusicXML-only + PDF-only scores that look like the same piece. */
  pairSuggestions: () => invoke<[string, string][]>('pair_suggestions'),
  combineScores: (score: string, pdf: string, dismiss = false) => invoke<void>('combine_scores', { score, pdf, dismiss }),
  /** LIB-04: what the library opens on. */
  setHomeView: (view: HomeView) => invoke<void>('set_home_view', { view }),
  setMetadata: (id: string, metadata: Metadata) => invoke<void>('set_metadata', { id, metadata }),
  /** SET-03: instructions and part hints per score; the member using this library. */
  scoreInstructions: (id: string, set: string | null = null) => invoke<InstructionsData>('score_instructions', { id, set }),
  /** With `set`, the instructions of that set only (SET-03). */
  setInstructions: (id: string, instructions: { text: string; parts: PartHint[] }, set: string | null = null) =>
    invoke<void>('set_instructions', { id, instructions, set }),
  setMember: (name: string) => invoke<void>('set_member', { name }),
  /** SET-04: setlist id of a just-received .cantorset (once). */
  takeReceivedSet: () => invoke<string | null>('take_received_set'),
  search: (query: string) => invoke<string[]>('search_scores', { query }),
  createSetlist: (name: string) => invoke<string>('save_setlist', { name, setlist: null }),
  saveSetlist: (setlist: Setlist) => invoke<string>('save_setlist', { setlist, name: null }),
  deleteSetlist: (id: string, deleteScores = false) => invoke<void>('delete_setlist', { id, deleteScores }),
  renameSetlist: (id: string, name: string) => invoke<void>('rename_setlist', { id, name }),
  /** SET-01: the user's scores in this list that no other list has. */
  setlistOwnScores: (id: string) => invoke<{ file: string; title: string }[]>('setlist_own_scores', { id }),
  scoreSettings: (id: string) => invoke<ScoreSettings>('score_settings', { id }),
  saveScoreSettings: (id: string, settings: ScoreSettings) =>
    invoke<void>('save_score_settings', { id, settings }),
  /** PERF-03: starting note of one part, or every part as a chord. */
  /** Share: 'pdf' annotated PDF, '4sc' forScore score (id = score);
   *  'setlist' Cantor bundle, '4ss' forScore setlist (id = setlist). */
  exportItem: (kind: 'pdf' | '4sc' | 'setlist' | '4ss', id: string) => invoke<string>('export_item', { kind, id }),
  /** DATA-03: whole-library backup (share sheet) and restore. */
  backupLibrary: () => invoke<string>('backup_library'),
  restoreLibrary: async (f: File) => invoke<number>('restore_library', await fileBody(f)),
  pendingBackups: () => invoke<string[]>('pending_backups'),
  restorePending: (name: string, discard = false) => invoke<number>('restore_pending', { name, discard }),
  /** NFR-03/04 probe: log a timing plus the app's memory footprint. */
  perfMark: (name: string, ms: number) =>
    invoke<{ name: string; ms: number; memory_mb: number }>('perf_mark', { name, ms }),
  /** NFR-03 device self-test: ms since launch when it was asked for, else null. */
  perfSelftest: () => invoke<number | null>('perf_selftest'),
  /** LIB-06: correct one note of an imported score and save it. */
  correctNote: (file: string, part: number, measure: number, note: number, edit: string) =>
    invoke<void>('correct_note', { file, part, measure, note, edit }),
  /** COND-22 phase 3: set (empty text: remove) a lyric of a note. */
  noteLyric: (file: string, part: number, measure: number, note: number, verse: number, text: string, syllabic: string | null) =>
    invoke<void>('note_lyric', { file, part, measure, note, verse, text, syllabic }),
  /** COND-22: undo (or redo) the last note edit; false if there was none. */
  noteUndo: (file: string, redo = false) => invoke<boolean>('note_undo', { file, redo }),
  /** COND-22: the notes as they were before the first correction. */
  noteOriginal: (file: string) => invoke<boolean>('note_original', { file }),
  /** COND-22: bars whose notes do not add up to the time signature. */
  barCheck: (file: string) => invoke<BarProblem[]>('bar_check', { file }),
  /** LIB-10: bars that note reading may have got wrong, still to check. */
  barDoubts: (file: string) => invoke<BarToCheck[]>('bar_doubts', { file }),
  /** LIB-10: the user has checked this bar. */
  barChecked: (file: string, measure: number) => invoke<boolean>('bar_checked', { file, measure }),
  /** COND-22: scores of a published setlist corrected since it was sent. */
  conductorNotesChanged: (setlist: string) => invoke<string[]>('conductor_notes_changed', { setlist }),
  /** PERF-04: attach a recording to a score as its backing track. */
  attachTrack: async (file: string, f: File) =>
    invoke<void>('attach_track', await fileBody(f), {
      headers: { 'x-score': encodeURIComponent(file), 'x-name': encodeURIComponent(f.name) },
    }),
  removeTrack: (file: string) => invoke<void>('remove_track', { file }),
  /** PERF-04: can a song from Apple Music be the recording on this device? */
  appleMusicAvailable: () => invoke<boolean>('apple_music_available'),
  /** The system's song picker; null when cancelled. */
  appleMusicPick: (file: string) => invoke<TrackInfo['apple']>('apple_music_pick', { file }),
  appleMusicRemove: (file: string) => invoke<void>('apple_music_remove', { file }),
  /** How a song is chosen here: the system's picker (iPhone, iPad), our own search (Mac), or not at all. */
  appleMusicMode: () => invoke<'picker' | 'search' | null>('apple_music_mode'),
  /** The Mac: songs in the Apple Music catalogue that match. */
  appleMusicSearch: (term: string) => invoke<NonNullable<TrackInfo['apple']>[]>('apple_music_search', { term }),
  appleMusicChoose: (file: string, song: NonNullable<TrackInfo['apple']>) => invoke<void>('apple_music_choose', { file, song }),
  /** PERF-04: find the later bars in the recording by listening, from one known bar. Saves nothing. */
  findTrackBars: (file: string, visit: number, trackSec: number) =>
    invoke<{ anchors: [number, number][]; confidence: number }>('find_track_bars', { file, visit, trackSec }),
  /** PERF-04: the parts and the click silent (or back), so the recording is heard alone. */
  setPartsSilent: (on: boolean) => invoke<void>('set_parts_silent', { on }),
  /** PERF-04: a guess at the start in the recording, from its first sound. Saves nothing. */
  findTrackStart: (file: string) => invoke<number>('find_track_start', { file }),
  /** Seconds of rests before the first note of the score. */
  scoreFirstNote: (file: string) => invoke<number>('score_first_note', { file }),
  /** PERF-04: yes or no to the song that came with a set from the conductor. */
  appleMusicAccept: (file: string, useIt: boolean) => invoke<void>('apple_music_accept', { file, useIt }),
  /** PERF-04: the printed tempo (quarter notes a minute) and where each played bar starts at it. */
  scoreBars: (file: string) => invoke<{ bpm: number; starts: number[] }>('score_bars', { file }),
  /** PERF-04: the two bar marks that make the score run at this tempo. Saves nothing. */
  trackTempoMarks: (file: string, startSec: number, bpm: number) => invoke<[number, number][]>('track_tempo_marks', { file, startSec, bpm }),
  setTrackInfo: (file: string, offsetSec: number, markers: [number, number][], anchors?: [number, number][]) =>
    invoke<void>('set_track_info', { file, offsetSec, markers, anchors: anchors ?? null }),
  /** DATA-02: folder sync (iCloud Drive, OneDrive, Google Drive …). */
  syncNow: () =>
    invoke<{ folder: string | null; sent: number; received: number; changed: number; pending: number }>('sync_now'),
  chooseSyncFolder: (path?: string) => invoke<string | null>('choose_sync_folder', { path: path ?? null }),
  forgetSyncFolder: () => invoke<void>('forget_sync_folder'),
  syncFolderName: () => invoke<string | null>('sync_folder_name'),
  pdfUrlOf: (file: string) => invoke<string | null>('pdf_url_of', { file }),
  /** Text recognition on the device: title, composer, ... from page 1. */
  readTitlePage: (png: Uint8Array) => invoke<TitlePage>('read_title_page', { png: Array.from(png) }),
  /** Save the manual order of the library ('scores') or the setlist tabs. */
  setOrder: (kind: 'scores' | 'setlists', ids: string[]) => invoke<void>('set_order', { kind, ids }),
  pitchPipe: (channel?: number) => invoke<void>('pitch_pipe', { channel }),
  play: () => invoke<void>('play'),
  pause: () => invoke<void>('pause'),
  seek: (seconds: number) => invoke<void>('seek', { seconds }),
  setTempo: (scale: number) => invoke<void>('set_tempo', { scale }),
  status: () => invoke<Status>('status'),
  /** LIB-12: the device can scan sheet music with the camera. */
  scanAvailable: () => invoke<boolean>('scan_available'),
  /** LIB-12: system scanner → one PDF score named `name`; null if cancelled. */
  scanDocument: (name: string) => invoke<string | null>('scan_document', { name }),
  /** Import a picked file; returns the new score ids. */
  importFile: async (f: File) =>
    invoke<string[]>('import_bytes', await fileBody(f), {
      headers: { 'x-name': encodeURIComponent(f.name) },
    }),
  deleteScore: (file: string) => invoke<void>('delete_score', { file }),
  /** PLAY-11: "mix" = what you hear, "parts" = one learning track per voice. */
  exportAudio: (what: 'mix' | 'parts', format: 'm4a' | 'wav' = 'm4a') =>
    invoke<string[]>('export_audio', { what, format }),
  /** A-B loop over written measures a..=b (0-based); omit both to turn off. */
  setLoop: (a?: number, b?: number) => invoke<void>('set_loop', { a, b }),
  setClick: (c: { metronome?: boolean; countIn?: boolean }) =>
    invoke<void>('set_click', { metronome: c.metronome, countIn: c.countIn }),
  setChannel: (index: number, c: { volumeDb?: number; mute?: boolean; solo?: boolean }) =>
    invoke<void>('set_channel', { index, volumeDb: c.volumeDb, mute: c.mute, solo: c.solo }),
  applyPreset: (preset: 'my_part' | 'without_me' | 'balanced', index?: number) =>
    invoke<Strip[]>('apply_preset', { preset, index }),
}

export interface TitlePage {
  title: string
  subtitle: string
  composer: string
  arranger: string
  lyricist: string
  choir: 'SATB' | 'TTBB' | 'SSAA' | null
}

/** Library start view: grouping and the selected tab ('' = all scores). */
export type HomeGroup = 'setlists' | 'genre' | 'tags' | 'composer' | 'arranger' | 'rating' | 'difficulty'
export interface HomeView {
  group: HomeGroup
  tab: string
}

/** PLAY-09: instruments for a whole choir (GM programs per role, per divisi line). */
export interface VoiceSet {
  id: string
  name_sv: string
  name_en: string
  choir: string
  roles: Record<string, number[]>
}
