# Sites

A site is the `site.yaml` that lists which trips are served together, and who may see them.

```yaml
apiVersion: taac/v1alpha4
kind: Site
metadata:
  title: Our trips # or per language: { en: Our trips, ru: Наши поездки }
access: github # optional: sign in with GitHub to see anything (public by default)
source: # optional: link every card and issue to its line in the repository
  repo: https://github.com/you/trips # branch: main, dir: '' (the site file's folder in the repository)
trips:
  - path: trips/lisbon.yaml
  - path: trips/japan # a trip split into a directory
    public: true # optional: anyone may see this trip, even on a github site
```

## Who Sees What

On a `public` site, which is the default, everything is open. On a `github` site, people sign in with GitHub and each
sees the trips they're a member of: a member is matched by their `github` username, or by a github.com link in their
`links`. A `public: true` trip stays open to everyone either way.

A member's `role` decides what they can do: `member`, the default, can do everything, while `viewer` can look and
comment but doesn't tick anything off.

## Secrets

A site says where its trips' secrets are kept, under `secrets:`, in the order to look them up, and each person gets a
value from the first source they can read that has it:

```yaml
access: github
secrets:
  # Values the server reads and shows to signed-in members, here from a mounted Kubernetes secret.
  - id: server
    server: { dir: /run/secrets/taac }
  # A KeePass file only browsers open, for two people, on every trip they're on.
  - id: alex-sam
    kdbx: vaults/alex-sam.kdbx
    owners: [Alex, Sam]
  # One trip's vault, for everyone on it.
  - id: lisbon
    kdbx: vaults/lisbon.kdbx
    trips: [trips/lisbon.yaml]
```

Each source serves the members of its `trips` (every trip, if left out), or only its `owners` among them, and
`viewers: true` lets in members with `role: viewer` too. On top of that, a value only goes to the people of the plan,
reservation or idea that names it, so Sam doesn't see the reference for a flight only Alex takes.

Names don't need to be unique across people, because sources are looked up per person. When Alex and Sam each have a
vault of their own (`owners: [Alex]` and `owners: [Sam]`) and both keep a `PASSPORT` entry, the trip only names
`{ secret: PASSPORT }` once and each of them sees their own. Distinct names are only needed for values one person
sees side by side, like the references of two flights, or for everyone's values kept in one shared vault.

- **`server`**: the server holds the values and hands them out once people sign in, so it needs `access: github`.
  Adding someone to a trip is all it takes for them to see its values. It reads them in one of these ways:
  - `dir`: a directory with one file per secret, named after it, such as a mounted Kubernetes or Docker secret.
  - `file`: a `.env`, YAML or JSON file of `NAME: value`.
  - `env`: environment variables starting with a prefix, so `env: TAAC_SECRET_` reads `CASA_DOOR` from
    `TAAC_SECRET_CASA_DOOR`.
  - `exec`: a command that gets every name the site uses on stdin, one per line, and prints `NAME: value` lines (YAML,
    JSON or `.env`). The server runs it once and keeps the answer until it restarts, which suits secret managers that
    count calls, such as `exec: [op, inject, -i, /etc/taac/secrets.tpl.yaml]` with 1Password.

  Paths are where the server finds them, and `taac build --reveal` reads relative ones from the site's directory.

- **`kdbx`**: a KeePass 4 file in the repository, which the site serves still encrypted to the people it's for and
  their browser opens with its password, which never reaches the server. It's the place for what shouldn't be readable
  on the server at all, like passport scans, and the only place for files. Fill it with
  [`taac secret`](cli.md#secrets) or any KeePass app: an entry's title is the secret's name, its password the value and
  its attachments the files. Old versions stay in git history, so changing the password doesn't lock out a copy someone
  already has.

On the site, the lock in the top bar opens vaults, and so does tapping a secret that's still in one. "Remember on this
device" keeps the password in the browser, encrypted with a key the browser can't hand out, until Lock or signing out
forgets it. A vault can keep another vault's password (`taac secret link`), so one password opens both. Values a page
showed stay there offline, until signing out.

## Sharing a Trip

Members can make view-only links from Share on any of a trip's pages. Whoever has the link sees that one trip without
signing in, read-only, for a day, a week, a month or for good, until any member revokes it.

## Discussions and Notifications

Every plan, day, idea, task and packing item (and the trip itself) has a speech bubble to discuss it; viewers can
comment too. The bell in the top bar collects what the others said and settled, changes to the plan, and reminders of
what's due, and each kind can also come as a browser notification.

The trip's own data never changes from the site: plans change through commits. What the site does store is
conversation and progress, like ticks on the packing list and on tasks.

## Linking Back to the Files

With `source`, every card and every validation issue links to `<repo>/blob/<branch>/<file>#L<line>`, and issues offer
the YAML to paste. The overview's "Recent changes" and the "changed since your last visit" marks come from the
repository's history as well: they replay the last 30 commits that touched each trip.
