# Plugins

The `taac` CLI runs sandboxed WebAssembly plugins through [Extism](https://extism.org) for what needs the network,
like checking a train against today's timetable. Offline builds, `taac validate` without `--online` and the website
(`taac-wasm`) never load plugins or make network calls.

A plugin says what it offers (`route.plan`, `route.verify`) and the CLI picks one by that: `--plugin` when given, then
the first enabled plugin in `site.yaml` that offers it, then the plugins built into `taac`. Building the CLI with
`--no-default-features` leaves the plugin runtime out entirely.

## Transitous Route Provider

`plugins/transitous` connects to the [Transitous API](https://transitous.org/api/) (MOTIS 2) to:

- **Plan routes** (`taac route plan`) and print ready-to-paste `taac/v1alpha4` YAML (`places:` and `itinerary:`).
- **Find places by name** (`taac place find`, `taac place check`): see [Checking Places](#checking-places).
- **Verify scheduled legs** (`taac route check` and `taac validate --online`): checks that a connection exists at the
  declared time and that the plan leaves enough time for the ride (walks to and from the platform aside), matches
  `transport.carrier` and `transport.number` exactly as the timetables name them (in `config.language`, English by
  default, where the feeds have it), handles far-future dates outside GTFS coverage gracefully, and suggests
  alternative departures when a route has changed.

It's built into release binaries, so it works without any configuration. Building `taac` from source, run
`task plugins` before `cargo build` to bundle it; the compiled plugin lands in `crates/taac-plugins/bundled/`.

## Configuring Plugins in `site.yaml`

A plugin without `path` is the built-in one of that name, so this only adds a contact to Transitous's requests:

```yaml
apiVersion: taac/v1alpha4
kind: Site
metadata:
  title: Our trips
plugins:
  transitous:
    config:
      # Optional: appended to the User-Agent header
      contact: you@example.org
      # Optional: the language timetables name carriers and trains in, where the feeds have it (default en)
      # language: en
      # Optional: a self-hosted MOTIS instance or staging; the sandbox follows it
      # baseUrl: https://staging.api.transitous.org/api
  # A plugin of your own, next to site.yaml, with an API key from the site's secrets.
  my-routes:
    path: plugins/my-routes.wasm
    allowedHosts: [api.example.com]
    config:
      apiKey: { secret: MY_ROUTES_KEY }
trips:
  - path: trips/lisbon.yaml
```

- `allowedHosts`: the only hosts the plugin may reach. Without it, the host of `baseUrl` when that's set, otherwise
  the hosts the plugin asks for. Wildcards (`*`) are rejected.
- `config`: settings passed to the plugin. A value can be `{ secret: NAME }`, looked up in the site's
  [secret sources](sites.md#secrets) like a trip's secrets, so keys stay out of `site.yaml`; a vault asks for its
  password, or reads it from `--vault-password-env`.
- `enabled: false` turns a plugin off without removing it, built-in ones included.

## Usage Examples

Plan a route using place names from a trip (or raw `lat,lon` coordinates):

```bash
taac route plan \
  --trip examples/demo/site.yaml \
  --from "Cais do Sodré" \
  --to "Belém" \
  --time 2026-11-30T09:00:00+00:00
```

Check all scheduled transit/walk/ride legs in a site or trip (optionally filtered by `--trip` and `--day`):

```bash
taac route check examples/demo/site.yaml
```

Check only the legs added or changed in the git index, as a pre-commit hook would. A leg counts as changed when its
times, carrier, number or the coordinates of its places differ from `HEAD`. `--fail-on-mismatch` exits non-zero when the
timetable disagrees on schedule, duration, carrier or number, while a leg Transitous doesn't cover or a provider that
can't be reached stays a warning:

```bash
taac route check site.yaml --staged --fail-on-mismatch
```

Run both offline validation and online route verification together:

```bash
taac validate examples/demo/site.yaml --online
```

When the provider can't be reached or the request budget runs out, the check stops with a `route.unavailable` warning
instead of failing, so the offline results still count.

## Request Limits

- Responses are cached locally for 24 hours (`$XDG_CACHE_HOME/taac/plugins` or `~/.cache/taac/plugins`).
- Live requests are paced (250 ms apart) and capped per run (`--max-requests`, default `50`).
- Every request sends `User-Agent: taac/<version> (+https://github.com/trip-as-a-code/taac)`, plus `contact` when set.

## Checking Places

`taac place check` looks up each place's [`listedAs`](trips.md#places) near its pin and warns when map data has no
place of exactly that name there (`place.unlisted`), or has it further than `--max-distance` metres from the pin
(`place.far`; 500 by default, more for airports and parks):

```bash
taac place check site.yaml --max-requests 300
```

- Names match exactly, however they're written: `IZU-NAGAOKA` is `Izu-Nagaoka`, `７０９` is `709`. Nothing is
  guessed: `Shin-Yokohama` isn't `Kita-Shin-Yokohama`, and `Hikari 709` isn't `ひかり709号`.
- A place of the same name more than 20 km away is another place, not a wrong pin.
- Places without `listedAs` aren't checked. `--suggest` looks them up by their key and prints what map data has near
  each pin, to choose a `listedAs` from; suggestions never fail the check.
- Each place looked up is one request, so a site with many places needs a higher `--max-requests`.

`taac place find "Izu-Nagaoka Station" --near 35.03,138.94` prints what it finds as `places:` YAML.

## Transitous Terms of Use

The public Transitous service (`https://api.transitous.org/api/`) is community-run for **free, open-source,
non-commercial** projects:

- **Non-commercial use only**: don't point commercial deployments at `api.transitous.org`. Set `config.baseUrl` (or
  `--base-url`) to your own MOTIS instance instead.
- **Attribution**: every command that uses it prints attribution linking to
  [Transitous Sources](https://transitous.org/sources/) (and OpenStreetMap).
- **Resource usage**: Transitous asks to
  [coordinate with them](https://transitous.org/api/#resource-usage) when a use case needs many requests (more than 720
  `/plan` requests in 24 hours, many users, automated requests). Checking your own trips now and then is well below
  that; a site checked by CI on every push may not be.

## Writing a Plugin

A plugin is any Extism module that exports `taac_plugin_info` and the functions for what it offers, speaking the JSON
types in `crates/taac-plugin-api` (`taac-plugin/v1`). `plugins/transitous` is a complete example in Rust.
