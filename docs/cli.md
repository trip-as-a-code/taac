# Command Line

The `taac` command checks trips and builds everything except the website from them.

## Installing

Build it from source with Rust (the version is in the repository's `mise.toml`):

```bash
cargo install --git https://github.com/trip-as-a-code/taac taac-cli
```

Prebuilt binaries for Linux and macOS come with each [release](https://github.com/trip-as-a-code/taac/releases), and
[mise](https://mise.jdx.dev/) installs them with `mise use github:trip-as-a-code/taac`.

## Commands

```bash
taac validate site.yaml            # or a single trip file or directory
taac validate site.yaml --online   # also verify routes online (Transitous is built in)
taac route plan --from 38.7058,-9.1445 --to 38.6975,-9.2032 --time 2026-11-30T09:00:00+00:00
taac route check site.yaml         # check scheduled transit/walk/ride legs online
taac route check site.yaml --staged --fail-on-mismatch   # only legs changed in the git index, for a pre-commit hook
taac place find "Izu-Nagaoka Station"      # a place by name, as `places:` YAML
taac place check site.yaml         # warn where a place's pin is far from where its name is
taac build site.yaml --out dist    # ICS, GeoJSON, Beancount and Markdown for each trip
taac build site.yaml --reveal      # the same, with confidential values filled in, for yourself only
taac export site.yaml              # the JSON the website is built from
taac schema --out schema           # the JSON Schemas for trip and site files
```

`validate` prints every problem with the file and line it's on, and exits non-zero if any of them is an error, which
makes it a good CI step. It is strictly offline by default; pass `--online` (or use `taac route plan` / `taac route check`)
to run sandboxed [Extism plugins](plugins.md).

`build` writes, for each trip, a calendar (`.ics`), a map (`.geojson`), a [Beancount](https://beancount.github.io/)
ledger and a Markdown itinerary, each for the whole trip and for every person and group. `--reveal` resolves
`{ secret: NAME }` values from the site's [secret sources](sites.md#secrets) in order, asking for each vault's password
(or reading it from `--vault-password-env`), then from `.env`, `secrets.yaml` or the environment. A source it can't
reach from your machine is skipped with a note. Keep its output to yourself.

## Secrets

`taac secret` fills the site's KeePass vaults without opening KeePass, each asking for the vault's password or reading
it from `--password-env`:

```bash
taac secret init --vault alex-sam                      # create the vault's file
taac secret fill --vault alex-sam                      # ask for each secret its trips name that it lacks
taac secret set CASA_DOOR --vault alex-sam             # set one value (or pipe it in with --stdin)
taac secret attach CASA_REF voucher.pdf --vault alex-sam
taac secret link --vault alex-sam --to lisbon          # keep lisbon's password in it: one password opens both
taac secret verify --vault alex-sam                    # fails when a secret is in no source at all
taac secret list --vault alex-sam                      # what it keeps, values masked unless --reveal
```

`--vault` can be left out when the site has a single vault, `--site` points at a `site.yaml` other than the one in the
current directory, and `fill` / `verify` ask for each secret in the vaults its people can open: for each of them, the
broadest vault whose `owners` are all on that plan, so a personal secret isn't asked for in a shared vault and a shared
one isn't repeated in every personal vault. Someone without such a vault gets it in the narrowest vault they're in.
