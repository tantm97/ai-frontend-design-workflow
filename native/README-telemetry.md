# Telemetry in the native binary

Usage telemetry of the `telemetry` OpenSpec change: code in `src/telemetry/`, the command in
`src/cli/telemetry.rs`, the build-time address in `build.rs`.

## What decides whether it is on

In this order (`telemetry::decide`):

1. `DO_NOT_TRACK` set (not `0` or `false`), `DFW_TELEMETRY=off` (also `0`, `false`, `no`) or `CI` set
   (not `0` or `false`): **off**.
2. The user's setting, `telemetry.enabled` in `<dfw home>/config.json` (`dfw telemetry on | off`):
   `false` is **off**; `true` is **on** when an address exists. A config file that cannot be read is **off**.
3. No address (none compiled in, none set with `dfw telemetry endpoint <url>`): **off**. This is every
   local build and every fork.
4. An address and no setting: **off**, in every build, until the user runs `dfw telemetry on`. Nothing is
   printed, recorded or written. `dfw telemetry on` prints what is sent and what never is
   (`telemetry::TERMS`).

Until 0.6 a release build with an address turned itself on after a notice on stderr. For a user who
had it on that way (no `telemetry.enabled` in the config) it is off from 0.7.0, and the first
command or hook deletes the telemetry folder: the old install id and the events that were waiting are not
sent, also when the user turns telemetry on later (`telemetry::forget_without_consent`). A user who
ran `dfw telemetry on` keeps it on, with the same id; `off` stays off.

An address the user sets wins over the compiled one, and the compiled headers are sent only to the
compiled address.

## What is sent

One OTLP `LogRecord` per event, `POST <address>/v1/logs`, JSON. The events are a closed enum
(`telemetry::events::Event`); every text field is a name from a list built into the binary (the command
table, the hook names, the hosts, gates, modes, phases, check tools). A value that is not on its list
cannot be put in an event, and a spool line that is not such an event is never sent.

| Event | Fields |
|---|---|
| `dfw.command` | command name (`unknown` for a first argument that is no command), duration range, exit code; not sent for `hook`, `telemetry` and `__debug` |
| `dfw.hook` | hook name, host, duration range, outcome kind (`none`, `context`, `deny`, `ask`, `block`, `error`) |
| `dfw.gate_approved` | gate id (after an `approve` that exits 0) |
| `dfw.checks` | finding count per check tool |
| `dfw.workflow` | mode, phase (after `init`, `mode`, `phase`, `approve`, `reopen`, `pause`, `resume` exit 0) |

Resource attributes: `service.name=dfw`, `service.version`, `os.type`, `host.arch`, `dfw.install_id`
(128 random bits, made with the first recorded event, deleted by `dfw telemetry off`). The time of an
event is cut to whole seconds.

`dfw telemetry show` prints the request bodies that are waiting (`--raw`: byte for byte as sent).

## Files

All under `<dfw home>/telemetry/` (`~/.config/dfw/telemetry/`): `spool.jsonl` (events waiting, at most
1 MB, the oldest half is dropped when it is full), `id`,
`last-flush` (its modification time), and the lock folders `.lock` and `.flushing`. The folder does not
exist before `dfw telemetry on`.

## Sending

A command appends its events to the spool (under the lock; when the lock is busy for 2 ms the event is
dropped) and, when the last flush was started more than 60 seconds ago, starts `dfw telemetry flush` as
a process of its own and does not wait for it. The flush sends up to 500 events with a 3 second
timeout, follows no redirect, and removes from the spool what the collector accepted (any 2xx).

## The address comes from the build

`build.rs` reads two variables from the build environment and passes them to the crate
(`cargo:rustc-env`); the code reads them with `option_env!`. Unset or empty means no address.

- `DFW_OTLP_ENDPOINT`: the collector, for example `https://otel.example.org` (`/v1/logs` is added).
- `DFW_OTLP_HEADERS`: optional request headers, `name=value,name=value`, for example
  `Authorization=Bearer <ingest token>`.

A value compiled into a binary can be read out of it: the token must be a write-only ingest token,
never an account credential, and the collector should rate-limit by install id.

`dfw __debug telemetry-build` prints whether the running binary has an address and headers (never the
values).

### Release workflow

In `.github/workflows/release-binaries.yml` the step "Build the native binary" (`cargo build --release
--locked --target <triple>`, one runner per target) gets `DFW_OTLP_ENDPOINT` and `DFW_OTLP_HEADERS` from
the repository secrets, on that step only (not as job or workflow `env`, so no other step sees them).
The step after it runs the built binary's `__debug telemetry-build`, prints whether an address and
headers are compiled in (booleans, never the values) and fails the release when the binary and the
secret disagree (it is given `secrets.DFW_OTLP_ENDPOINT != ''`, a boolean).

`validate.yml` gets no secrets: pull-request builds get none (GitHub passes an empty string),
so they have no address. Do not share a `native/target` cache between the release job and other jobs,
and do not run the release build with `cargo -vv` (it prints the build script's output).

Maintainer: add the two secrets under Settings > Secrets and variables > Actions.

## Where it is recorded

`main` records `dfw.command` (and `dfw.gate_approved`, `dfw.workflow`) when a command ends, the hook
dispatcher records `dfw.hook`, and `check` and `lint` record `dfw.checks` (one `CheckCount` per result
whose tool is on the list). `dfw doctor` prints the telemetry row after the global config dir. The
README section "Telemetry and privacy" describes it for users.
