# Installing dfw

[Back to the README](../README.md). The one line that installs dfw is there; this page has the rest: other ways to install, every option, what is needed, and how to take dfw away.

## What the installer does

On macOS and Linux `install.sh` downloads the `dfw` binary for your OS from the GitHub release, checks its SHA-256 against the release's `SHA256SUMS`, links it as `~/.local/bin/dfw`, then registers everything with Claude Code and GitHub Copilot, whichever is installed.

Options go after `sh -s --`, for example `curl -fsSL .../install.sh | sh -s -- --scope project`. `DFW_VERSION=<version>` installs a given release.

The installer adds the `dfw-marketplace` to each tool, installs `dfw` (its plugin dependencies pull in the seven design skills), sets up the Impeccable engine (telemetry off) and runs `dfw doctor`. Screenshots and the layout check use the Chrome, Edge or Chromium already on your machine; only when none is found does the installer download Google's headless Chrome once. Then restart Claude Code (or `/reload-plugins`) and type `/dfw`.

## Windows

Run the same line in Git Bash. There `install.sh` installs `dfw-<version>-win32-x64.exe` as `~/.config/dfw/bin/<version>/dfw.exe` and writes `~/.local/bin/dfw` as a small script that runs it (Git Bash would copy the file instead of linking it). CI runs install.sh under Git Bash on Windows against a fake release that serves the real binary, then the hand-off to `dfw install` and `dfw uninstall`, both launchers, each host's hook command lines and the Studio ([Limits](#limits) says what is not tested). Or download `dfw-<version>-win32-x64.exe` from the [releases](https://github.com/tantm97/ai-frontend-design-workflow/releases), check it against `SHA256SUMS`, save it as `%USERPROFILE%\.config\dfw\bin\<version>\dfw.exe` and run `dfw.exe install`. If you already have Node.js 22+, `npx github:tantm97/ai-frontend-design-workflow` does the same download and check on any OS.

## Options of `dfw install`

- `--host auto|claude|copilot|all`.
- `--scope user|project|local` (`project` shares it via `.claude/settings.json`).
- `--source <path|owner/repo>` (another marketplace source, for example a local clone; a `dfw-marketplace` registered from a different source is replaced, unless something else is still installed from the old one: then dfw changes nothing and says what; without `--source` the registered source stays).
- `--marketplace <name>` ([From another marketplace](#from-another-marketplace)).
- `--no-runtime` (no browser check, no Impeccable engine).
- `--quiet` (does not echo the commands it runs).

## Update and remove

`dfw uninstall` (`--host`, `--scope`, `--marketplace`) removes dfw and the seven skills from the tools again; project files, `~/.config/dfw` and `~/.local/bin/dfw` stay. It fails (exit 1) and says why when there was nothing to remove, or when a tool did not remove everything: then it names what is left, and you can run it again.

Both commands stop before they change anything when a tool's list of installed plugins cannot be read.

Running the installer again upgrades an installed dfw to the newest release, with the skills that come with it. Updating only the plugin `dfw` through your AI tool leaves those skills as they are. If you once installed with `--source ...#v...`, you stay on that version: `dfw install` says so near its end, with the command that leaves it for each AI tool. dfw refuses that while another project still has dfw from the old source, and names it. A dfw that was installed for one project (`--scope project` or `local`) is updated in that project, with the same option. Afterwards run `dfw doctor` in a terminal: it says so when your AI tool still runs another version.

At its end `dfw install` removes the programs of older versions from `~/.config/dfw/bin/` and names them. The new program does it itself, after dfw was installed in your tools: an install that fails removes nothing. A later version and other files stay. So does an older program that something still runs by its version: a `dfw` of your shell (a link or a short script), or dfw's MCP server in OpenCode, Codex or Cursor. `dfw install` then names the file and what to do. Restart OpenCode, Codex or Cursor after an update when they use that server: one that still runs from a removed program fails.

A plugin of an older version (in a project, in another profile, or from a source with `#v...`) keeps its version, but its commands and hooks then run the newest program and print a line about it; run there, `dfw doctor` names it. For the program of an older version: `DFW_VERSION=<version> sh install.sh`. The next `install.sh` of a newer version removes it again.

**Upgrading GitHub Copilot from 0.6.1 or earlier** (when Copilot had its own `dfw-copilot` plugin folder): run `dfw install --host copilot` once with a newer dfw. It replaces the old dfw with the one from `plugins/dfw`; `dfw doctor` warns while the old layout is installed. By hand: `copilot plugin uninstall dfw`, then `copilot plugin install dfw@dfw-marketplace`.

Version 0.5.x was the last Node.js-based dfw. Reinstalling 0.5.x (`DFW_VERSION=0.5.2 sh install.sh`) brings the Node runtime back; project files are unchanged between the two.

## Without the installer

Claude Code: `claude plugin install dfw --marketplace tantm97/ai-frontend-design-workflow`, or in two steps `claude plugin marketplace add tantm97/ai-frontend-design-workflow` and `claude plugin install dfw@dfw-marketplace`; the seven design skills come with it. GitHub Copilot CLI: `copilot plugin marketplace add tantm97/ai-frontend-design-workflow` then `copilot plugin install dfw@dfw-marketplace` (and the seven skills the same way). Both tools install the same plugin folder, `plugins/dfw`: Claude Code reads `.claude-plugin/plugin.json`, Copilot the root `plugin.json`, and each loads only its own skill, agents and hooks from `hosts/claude/` or `hosts/copilot/`.

This installs the plugin only. The `dfw` binary, which every command and hook calls, comes with `dfw setup --binary`: at the first `/dfw` the agent asks you, Claude Code asks once more before the command runs, and the binary of the plugin's version is downloaded from the GitHub release, checked against `SHA256SUMS` and put into `~/.config/dfw/bin/<version>/`. Nothing else is changed, and dfw asks before it downloads. GitHub Copilot cannot ask from a hook, so there you run the printed line in a terminal. Until the binary is there, hooks do nothing (so there is no approval lock); a session in a project with a dfw design says so at its start, in Copilot through the agent. After an update of the plugin the older binary goes on working, and the same command fetches the new one. If the release has no files yet, the command says so and names the newest one that has. On Windows it needs Git for Windows. A terminal of your own has no `dfw`; `install.sh` adds it.

On a slow connection Claude Code gives up after 120 seconds ("Git clone timed out"); the repository is a download of about 14 MB. Give it more time: `CLAUDE_CODE_PLUGIN_GIT_TIMEOUT_MS=600000 claude plugin install dfw --marketplace tantm97/ai-frontend-design-workflow`.

## OpenCode, Codex and Cursor

`dfw mcp install opencode|codex|cursor|all` adds dfw's MCP server (workflow guide, CLI and a write-gate check) to that tool's config (`--print` to preview). MCP cannot block the tool's own file writes, so the approval gates are advisory there. While the design is locked, the server refuses `dfw pause` and `dfw reopen` and gives you the command to run in a terminal; an agent that also has a shell can run them there, and nobody is asked.

## What dfw needs

- Claude Code with a Claude subscription (no API key needed), or GitHub Copilot CLI.
- The `dfw` binary (from `install.sh`, or `dfw setup --binary` after your yes). Python 3 (UI UX Pro Max search), git (G2 needs the project to be a git repository).
- Optional, Node.js 22+ for two tools only: the vendored skills' own scripts (Hallmark sloplint, Taste copy-lint), which `dfw check` reports as NOT VERIFIED without it, and Lighthouse (`dfw check --lighthouse`, through `npx`). dfw itself never needs it.
- Release binaries: macOS (Apple silicon, Intel), Linux (x64, arm64; static, so any distribution runs them, with glibc of any version or musl as on Alpine) and Windows (x64).
- A Chromium-based browser for screenshots and the layout check: your installed Chrome / Edge / Chromium / Brave (driven headless over the DevTools protocol, no npm packages), `DFW_BROWSER=/path/to/chrome`, or `dfw setup --browser` (Google's chrome-headless-shell, once, into `~/.config/dfw/browser`). The headless shell needs glibc: on Linux without it (Alpine), install the system Chromium (`apk add chromium`) or set `DFW_BROWSER`; `dfw setup --browser` and `dfw doctor` say so. Web fonts used by designs are cached in `~/.config/dfw/cache/fonts`.

## Copies, switches and other marketplaces

If you already installed any of these skills from their original marketplaces, disable those copies (`dfw doctor` warns about duplicates), otherwise both load.

Per project you can turn dfw off in `.claude/settings.json`:

```json
{ "enabledPlugins": { "dfw@dfw-marketplace": false } }
```

Do not turn off one of the seven design plugins while dfw is on. dfw depends on them, and Claude Code then loads nothing of dfw: no command, no hook, so no approval gate, and it says so only on its plugin screen (`/plugin`). The same happens when one of them is not installed. `dfw doctor` says so. It answers for a session in the folder you run it in, and says ok only when it has proof that dfw's hooks run there; what it cannot read or does not know it names, with the reason.

### From another marketplace

Another marketplace can carry dfw under its own name. It must carry the seven design plugins too, under the same names, because Claude Code looks for them in the marketplace dfw came from. Install dfw from it with the tool's own `plugin install dfw@<name>`, or with `dfw install --marketplace <name> --source <owner/repo or folder>` (without `--source` when the marketplace is already registered). After that `dfw install`, `dfw uninstall` and `dfw doctor` work with that marketplace by themselves; they never remove or replace it, and touch only plugins that are provably dfw's: another plugin that is also called `dfw` stays as it is. Use one marketplace: with dfw from two, every hook runs twice (`dfw doctor` says so). The binaries come from the `repository` in `core/manifest.json`; a fork that releases its own changes it there and in `install.sh`, then runs `npm run build` (`npm run validate` compares the two).

## How dfw runs

dfw is one native program (written in Rust, 8 to 10 MB depending on the OS, no runtime to install). It carries the Studio, the templates, the starter kit, the style guides, the icons and the workflow guide inside, so it runs from any folder. The plugin's `bin/dfw` launcher (`bin/dfw.cmd` on Windows), which Claude Code puts on `PATH` and every hook calls (`dfw hook <name>`), starts the binary installed for the plugin's version, `~/.config/dfw/bin/<version>/dfw` (`DFW_HOME` or `XDG_CONFIG_HOME` move that folder). When the plugin was updated before the matching binary was installed, it runs the newest installed binary and says so on stderr; when none is installed it prints how to install one and exits with 127. A `dfw` of another version earlier on `PATH` (often an old `~/.local/bin/dfw`) would make typed commands and hooks run different versions; `dfw doctor` and the start of a session say so, with the command that mends it. `dfw setup --binary` downloads the binary of the plugin's version; `DFW_BIN=<path>` runs another build (development).

## Limits

- Release binaries are not code-signed. Releases after 0.7.0 have a signed provenance attestation instead: `gh attestation verify dfw-<version>-<platform> --repo tantm97/ai-frontend-design-workflow --signer-workflow tantm97/ai-frontend-design-workflow/.github/workflows/release-binaries.yml` shows that a file was built by this repository's release workflow. `install.sh` checks the SHA-256 only.
- The Linux binaries are static (musl) and run on any distribution, but the programs dfw downloads are glibc builds: on Linux without glibc (Alpine) rendering needs the system Chromium (`apk add chromium`), and the Impeccable engine has no build, so `dfw check` reports Impeccable as not verified there.
- On every pull request CI runs one user's path on Windows (windows-latest), macOS and Linux with the real binary: install.sh under Git Bash, `dfw install` and `dfw uninstall` with fake `claude.cmd`/`copilot.cmd`, both launchers (`bin/dfw` under Git Bash, `bin\dfw.cmd` from cmd.exe), each host's hook command lines as written in its hooks file (bash; Windows PowerShell and pwsh for Copilot) and the Studio, in folders whose names hold a space and a non-ASCII letter. Not tested: a real Windows desktop with the Claude Code or Copilot apps, how Copilot itself starts its PowerShell hook, a non-admin user, antivirus, a real download from the release, and ARM64 Windows.
- Through `dfw.cmd`, a value typed inside double quotes that holds no `"` and no `%name%` reaches dfw unchanged (`&`, `!`, `%`, `^`, parentheses and spaces included); an unquoted or `^`-escaped value, a `"` inside a value, and `%name%` (cmd.exe expands it before dfw sees it) are not supported.
- Limits of install, uninstall and `dfw doctor`:
  - On Windows, Copilot's PowerShell hook runs the first `dfw` on `PATH`, not the plugin's own. With another version there, the version `dfw doctor` gives for the hooks can be wrong.
  - `dfw doctor` does not see switches of the command line (`claude --settings`, `--bare`), Claude Code policies in the Windows registry, an organization's Copilot policies, or what a session that is already open has loaded.
  - `--scope` is for Claude Code only; Copilot has one installation. `dfw uninstall --scope project` (or `local`) removes only the dfw of the current folder, leaves Copilot alone, and refuses `--host copilot` and `--host all`. The `dfw-marketplace` registration stays while anything Claude Code has installed comes from it, in any scope or folder, because Claude Code removes those plugins with it; dfw lists what is left and how to remove it. Without `--scope`, once nothing comes from it, the registration also goes from the `.claude/settings.json` of the current folder.
