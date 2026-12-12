// The web export produced by taac-core (`crates/taac-core/src/export.rs`).

export type ISODate = string
export type ISODateTime = string

export interface Diagnostic {
  severity: 'error' | 'warning'
  code: string
  message: string
  file?: string
  trip?: string
  item?: string
  /** The specifics, for phrasing the message in the interface's language. */
  params?: Record<string, string>
  /** YAML that fixes it, ready to paste into the entry. */
  fix?: string
}

/** File (relative to the site file's directory) and 1-based line of an entry. */
export interface Source {
  file: string
  line: number
}

/** Web repository holding the trip files. */
export interface SourceRepo {
  repo: string
  branch: string
  dir: string
}

/** One string for every language, or one per language. */
export type Text = string | Record<string, string>

/** ECB reference rates against EUR, fetched when the site was built. */
export interface Rates {
  date: string
  /** Units of each currency per 1 EUR (EUR itself included). */
  rates: Record<string, number>
}

/** How the server reads a source's values: exactly one of these. */
export interface SecretProvider {
  file?: string
  dir?: string
  env?: string
  exec?: string[]
}

/** A place secrets are kept; never a value. */
export interface SecretSourceExport {
  id: string
  /** A KeePass file only browsers decrypt: where the build finds it and the site serves it. */
  kdbx?: { path: string; url: string }
  /** Values the server holds; the web build keeps this for the server only. */
  server?: SecretProvider
  /** Slugs of the trips it serves; empty for all. */
  trips: string[]
  /** GitHub usernames of its owners, lowercase; empty for every member. */
  ownerLogins: string[]
  viewers: boolean
}

export interface SecretCodeExport {
  label: string
  /** The secret's name, when the site has somewhere to look it up. */
  secret?: string
}

export interface SecretAttachmentExport {
  secret: string
  file?: string
}

export interface SiteExport {
  apiVersion: 'taac/v1alpha4'
  /** `github`: signing in with GitHub is required (see each trip's `public` and `logins`). */
  site: {
    title: Text
    description?: Text
    access: 'public' | 'github'
    source?: SourceRepo
    secrets?: SecretSourceExport[]
  }
  trips: TripExport[]
  diagnostics: Diagnostic[]
}

export type ItemKind =
  | 'flight'
  | 'train'
  | 'bus'
  | 'ferry'
  | 'transfer'
  | 'walk'
  | 'ride'
  | 'lodging'
  | 'activity'
  | 'meal'
  | 'other'
  | 'note'
  | 'free'
export type BookingStatus = 'required' | 'booked' | 'notRequired'

export interface Member {
  id: string
  name: string
  emoji?: string
  links?: string[]
  /** GitHub username: who signs in as this member; their picture stands for them. */
  github?: string
  /** Where their trip starts and ends (a place id), if not the trip's `home`. */
  home?: string
  /** What they may do on the site once signed in: `member` everything, `viewer` look and comment. */
  role: 'member' | 'viewer'
  /** ISO 4217 code this person pays with. */
  currency?: string
}

export interface Group {
  id: string
  /** Unnamed groups are shown by their members' names. */
  name?: string
  emoji?: string
  description?: string
  members: string[]
}

export interface Place {
  name: string
  /** [lat, lon] */
  geo: [number, number]
  category?: string
  address?: string
  url?: string
  /** Small thumbnail URL for the itinerary and map. */
  photo?: string
  /** Metres; set on areas. */
  radius?: number
  /** The name exactly as map data lists it, when the key reads differently. */
  listedAs?: string
}

export type DayPart = 'morning' | 'afternoon' | 'evening'

export interface Base {
  id: string
  title: string
  place: string
  from: ISODate
  to: ISODate
  nights: number
  members: string[]
  /** Id into `TripExport.parties`. */
  party: string
  notes?: string
}

export interface Money {
  amount: number
  currency: string
}

export interface Cost {
  amount: number
  currency: string
  /** What was actually charged, once booked. */
  charged?: Money
  /** Member ids who paid; empty for `each` or when nobody has paid yet. */
  paidBy: string[]
  /** Member ids the cost is for. */
  who: string[]
  label?: string
  estimate: boolean
  /** Paid in cash: nothing was charged, it converts at today's rate. */
  cash: boolean
  /** Charged later, on this date: until then the converted amount is an estimate. */
  due?: ISODate
  /** Nobody has paid yet: an estimate or a price to pay later. */
  unpaid: boolean
  /** Paid by `each`: everyone paid their own share. */
  each: boolean
  /** Nobody owes anybody for it: unpaid, `each`, or paid back. */
  settled: boolean
}

export interface Booking {
  status: BookingStatus
  deadline?: ISODate
  /** Not bookable before this: a day where it is sold, or an RFC 3339 time. */
  opens?: ISODate | string
  /** Won in a draw: entries close at `deadline`, results come out on `results`; `each` when everyone enters for themselves. */
  lottery?: { results: ISODate; each?: boolean }
  provider?: string
  url?: string
  hasReference: boolean
  /** The reference's secret name, when the site has somewhere to look it up. */
  reference?: string
  codes?: SecretCodeExport[]
  attachments?: SecretAttachmentExport[]
}

export interface Idea {
  id: string
  title: string
  source?: Source
  kind: ItemKind
  area?: string
  places: string[]
  members: string[]
  /** Id into `TripExport.parties`. */
  party: string
  priority: 'must' | 'maybe'
  duration?: 'hour' | 'halfDay' | 'day'
  /** When it is proposed for; absent without a date. */
  local?: Item['local']
  /** The choice (id into `TripExport.choices`) this is an alternative for. */
  choice?: string
  transport?: Transport
  /** How to book it if chosen; never `booked`. */
  booking?: Booking
  costs: Cost[]
  notes?: string
  url?: string
  tags: string[]
}

export interface Presence {
  id: string
  members: string[]
  party: string
}

/** People doing something together: `everyone`, a group id, or `a+b`. */
export interface Party {
  id: string
  members: string[]
  group?: string
}

export interface Item {
  id: string
  kind: ItemKind
  title: string
  source?: Source
  /** Booked under the same reference as this plan, which carries the price. */
  pricedWith?: string
  start?: ISODateTime
  end?: ISODateTime
  local: {
    date: ISODate
    time?: string
    offset?: string
    part?: DayPart
    endDate?: ISODate
    endTime?: string
    endOffset?: string
  }
  places: string[]
  members: string[]
  /** Id into `TripExport.parties`. */
  party: string
  transport?: Transport
  /** Overall booking state; a summary when there are several reservations. */
  booking: Booking
  /** Reservations when there are several, each with its people. */
  bookings?: (Booking & { members: string[]; costs: Cost[] })[]
  /** Every cost, its reservations' included. */
  costs: Cost[]
  contacts: {
    name: string
    role?: string
    hasPhone: boolean
    hasEmail: boolean
    phone?: string
    email?: string
  }[]
  notes?: string
  url?: string
  tags: string[]
  /** Blocker ids this plan may run through. */
  /** The choice this plan settles. */
  choice?: string
  overrides: string[]
  conflicts: { blocker: string; members: string[]; overridden: boolean }[]
}

export interface Blocker {
  id: string
  title: string
  members: string[]
  party: string
  strict: boolean
  notes?: string
  time?: { start: string; end: string; timezone?: string }
}

/** How a journey goes, as people read it; a rental service is the `carrier`. */
export interface Transport {
  /** The carriers' display names, joined. */
  carrier?: string
  number?: string
  /** Carrier and number names as timetables give them, where they read differently: searchable, not shown. */
  sourceNames?: string[]
  vehicle?: 'bicycle' | 'scooter'
}

/** A ticket, pass or rental covering an area on its days. */
export interface Pass {
  id: string
  title: string
  members: string[]
  party: string
  mode: 'transit' | 'bicycle' | 'scooter'
  /** Place id of the area. */
  area: string
  provider?: string
  url?: string
  /** Who holds it on which days, at what cost: one per `bookings` entry, or the pass itself. */
  shares: PassShare[]
  notes?: string
}

export interface PassShare {
  members: string[]
  party: string
  /** Inclusive stretches of days. */
  periods: { from: ISODate; to: ISODate }[]
  status: BookingStatus
  deadline?: ISODate
  opens?: ISODate | string
  /** Also budget lines with `item` = the pass's id. */
  costs: Cost[]
}

/** Something to get done before the trip; `required` means the trip depends on it. */
export interface Task {
  id: string
  title: string
  members: string[]
  party: string
  required: boolean
  /** Each of its people does it for themselves: ticked per person. */
  each: boolean
  due?: ISODate
  /** Done in the trip files; the site's ticks come on top. */
  done?: ISODate
  notes?: string
}

export interface DayBlocker {
  id: string
  members: string[]
  party: string
  wholeDay: boolean
  /** `HH:MM` in the trip's zone; `24:00` when it runs to midnight. */
  start: string
  end: string
}

export interface Amounts {
  planned: number
  committed: number
}

export interface CostLine {
  /** Item, idea, pass or packing item id; `spending-<n>` for a spending budget. */
  item: string
  /** Packing purchases only: the packing item's name. */
  title?: string
  /** The choice an idea is an alternative for: only the cheapest it still picks count. */
  choice?: string
  label?: string
  kind: string
  amount: number
  currency: string
  charged?: Money
  /** What balances use: `charged` if known, else the price. */
  settledAmount: number
  settledCurrency: string
  committed: boolean
  estimate: boolean
  /** Nobody has paid yet: `paid` is empty. */
  unpaid: boolean
  /** Nobody owes anybody for it: unpaid, `each`, or paid back. */
  settled: boolean
  /** Fraction each member bears (sums to 1). */
  shares: Record<string, number>
  /** Fraction each member paid (sums to 1). */
  paid: Record<string, number>
  /** Pays the payer back for everyone's share. */
  owedBy?: string
  /** Charged on this date: before it nobody has paid and nothing is owed. */
  due?: ISODate
  /** A spending budget's part (`groceries`, …, `unallocated`): set aside, not an expense. */
  category?: string
}

export interface Budget {
  /** The trip's default display currency. */
  base: string
  lines: CostLine[]
  ideas: CostLine[]
  /** For each choice, how many of its ideas still count as possible spend. */
  choices: Record<string, number>
  byCurrency: Record<
    string,
    {
      total: Amounts
      members: { member: string; paid: Amounts; share: Amounts; balance: number }[]
      settlements: { from: string; to: string; amount: number }[]
    }
  >
}

export interface TripExport {
  slug: string
  title: string
  summary?: string
  locale?: string
  timezone: string
  cover?: { emoji?: string; hue?: number }
  tags: string[]
  /** Where the trip starts and ends: a place id. */
  home?: string
  /** On a `github` site: open to everyone. */
  public: boolean
  /** On a `github` site: lowercase GitHub usernames who may see it, its members'. */
  logins: string[]
  startDate?: ISODate
  endDate?: ISODate
  currency?: { base: string }
  members: Member[]
  groups: Group[]
  parties: Party[]
  places: Record<string, Place>
  bases: Base[]
  basesDerived: boolean
  items: Item[]
  ideas: Idea[]
  blockers: Blocker[]
  tasks: Task[]
  passes: Pass[]
  /** Alternatives for one need, and the plans that settled them. */
  choices: { id: string; name: string; pick: number; notes?: string; settledBy: string[] }[]
  days: {
    date: ISODate
    /** Plans starting this day, in order. */
    items: string[]
    /** The day's notes (`kind: note`). */
    notes: string[]
    stays: Presence[]
    bases: Presence[]
    blockers: DayBlocker[]
  }[]
  budget: Budget
  packing: {
    category: string
    items: {
      id: string
      name: string
      members: string[]
      bought: boolean
      qty?: number
      bag?: string
      notes?: string
    }[]
  }[]
  /** Each secret the trip names, with the member ids it belongs to. */
  secrets?: Record<string, string[]>
  artifacts: {
    ics: string
    geojson: string
    beancount: string
    markdown: string
    /** The same files per member and per group (by id), with only what they take part in. */
    byParty: Record<string, { ics: string; geojson: string; beancount: string; markdown: string }>
  }
  diagnostics: Diagnostic[]
}
