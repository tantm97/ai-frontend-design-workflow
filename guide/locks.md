# What the locks protect

[Back to the README](../README.md). After an approval the design is locked. This page says what refuses a change, what asks you first, and what gets past both. **The locks catch mistakes early. They do not stop an agent that wants to get around them.**

## The gates

**Hard gates.** Direction (G1), design system (DS), design (G2) and the check of the app (G4) are yours to approve. A PreToolUse hook refuses writes to a locked design, to its lock and change log, to dfw's own records, to the project's Claude Code settings (they can switch the hook off) and to git's store, and every write in `review-only`; it does not refuse app code. An approval locks the design where it is: `design/approval.lock.json` holds a sha256 of every file, `design/CHANGELOG.md` says what each version changed, and git holds the versions ([Approved versions and git](versions.md#approved-versions-and-git)). G2 also needs every configured check to have run; `dfw approve G2 --accept-unverified` freezes without them only when the user accepts that. Every override of a gate check (`--accept-findings` at DS and G2, `--accept-unverified` and `--accept-open-comments` at G2, `approve DS --force` with option themes left, `phase --force`) is recorded in `.dfw/decisions.jsonl` with the flag, what it let through and the note; `dfw decisions` lists them.

**You confirm what records your decision.** When the agent runs `dfw approve`, `dfw reopen`, `dfw phase --force`, `dfw pause`, `dfw mode` or `dfw decide --level 1` in its shell, dfw has Claude Code ask you first, with a sentence that says what the command records and in which project. Where dfw cannot count on that question (GitHub Copilot, and Claude Code in `bypassPermissions`, `dontAsk` or an unknown permission mode) it refuses the command, and the agent asks you to run it in a terminal. It also refuses it, in every mode, when the project's `.dfw/state.json` cannot be read, and in a folder without a workflow when another part of the same call may bring one. Pause, resume, mode changes and reopens are in the decision log too. The log says how a command ran, not who typed it: `cli` for a shell (the agent's or yours), `agent` through the MCP server.

## What stays closed

The write gate also refuses the agent's writes to `config.json`, `engine-verified.json` and `bin/` in dfw's global folder (`~/.config/dfw`): that layer can widen `gate.allow`, so only `dfw config set ... --global` changes it.

By default the write gate keeps `design/approval.lock.json`, `design/CHANGELOG.md`, `design/approved/**`, `.dfw/state.json`, `.dfw/config.json`, `.dfw/config.local.json`, `.dfw/decisions.jsonl`, `.dfw/stack.json` and `.dfw/reviews/**` immutable for the agent's own tools (`gate.immutable`, a union across layers that a project cannot shrink): dfw commands change them. `gate.designPaths` and `gate.allow` do not open an approved, locked design, and a config file that cannot be read does not switch its gate off; `dfw reopen` and `dfw pause` do. (A `.dfw/state.json` that cannot be read still lets a write pass, with a line on stderr.)

## What the write gate sees

- The write gate decides every write of the file tools (Edit, Write, MultiEdit, NotebookEdit, apply_patch), also from a session opened in a folder above the project or in another one: the projects a written path lies in decide.
- A path is decided by where it leads: a `..` after a link counts from the folder the link leads to, as the system does it, and also as plain text, as a shell's `cd` does it; one of the two in a protected place is enough to refuse.
- While a design is locked, the gate also refuses what it has no room to check, and says so: a path longer than the system takes, a call that writes more than 1000 paths, a shell command nested more than 32 levels deep or that writes a relative path after a `cd` to a wildcard, and a write it could not decide within 8 seconds.
- One such write can still pass: a call that names more than 1000 files, made from a session in another project, when neither that project nor one that holds any of the first 1000 files has a locked design.
- A hook that the host itself ends before the gate has decided (or that cannot start) refuses nothing.
- The other hooks (checks after an edit, Studio comments) serve the project the session is in.
- From a session in a folder above the project, a command that removes a whole folder with projects inside (`rm -rf projects`) is not seen, and neither is a wildcard above them (`sed -i ... */design/...`).

## Shell commands

For shell commands (Claude Code's Bash, Copilot's bash tool on macOS and Linux; on Windows Copilot names its PowerShell tool `Bash` too, so the check does not run there; Claude Code's PowerShell tool is [below](#what-gets-past-the-question)) the write gate is a guard rail that catches common shell writes early, not a protection against a determined agent: it reads the command text and refuses the usual forms (redirections, `tee`, `sed -i`, `perl -i`, `cp`, `mv`, `rm`, `ln`, `touch`, `mkdir`, `chmod` and the like, `dd of=`, `git checkout -- <paths>`, `git restore`, `git rm`, `git mv`, through `;`, `&&`, pipes, `if`/`for`/`case`, functions, wrappers such as `sudo`, `env` and `timeout`, a `cd`, one level of `sh -c` and `$( )`). It also refuses a command on a protected folder itself, a link or not: `rm`, `unlink`, `chmod` (and `chown`, `chgrp`, `chflags`, `setfacl`) without `-R`, and an `ln`, `mv` or `install` that replaces a link (`ln -sfn`, `mv -T`) on `design/approved`, `.dfw` or `.dfw/reviews`, and a mode change of the project folder or a folder that holds it or dfw's global folder (`chmod 000 .`); a glob is decided for each match, so `rm design/*` or `chmod 644 *` at the project root is refused when it matches `design/approved` or `design`.

**It does not read:**

- a path made of a variable or a substitution's output
- here-strings, `eval`, `source`, a command piped into a shell, a second level of `sh -c`, `$'...'` with a backslash, `sed` scripts that write with `w`, interpreter code (`python -c`, `node -e`, scripts)
- any program not in its table (`xargs`, `find -delete`/`-exec`, `curl -o`, `sort -o`, `patch`, `gawk -i inplace`, formatters such as `npx prettier --write`, archive tools, `npm install`, `git switch`, `git checkout <path>` without `--`, `git checkout <branch>`, `git merge`, `git pull`, `git rebase`, `git cherry-pick`, `git revert`, `git reset`, `git clean`, `git stash`, `git apply`)
- a link made in the same command as the write through it
- `cd -P` and `cd` mixed in one command across links
- a protected folder's own entry reached through a link (`rm here/.dfw` with `here -> .`)
- what a link inside a locked `design/` leads to (`dfw approve G2` refuses such a link, so it can only be put there later)
- a locked `design/` that is a link to the project folder itself
- abbreviated GNU long options (`--no-deref`)
- the real folder a linked `.dfw` leads to (written by its own name)
- a mode change of the host's plugin launcher
- PowerShell (what a command there writes is not checked, while its dfw commands are asked about in Claude Code), and Git Bash paths such as `/c/...`

A shell command longer than 1 MB is not read and goes through, also while a design is locked; the hook says so on stderr. Real enforcement needs the host's operating-system sandbox. Each shell call starts the hook: about 5 ms for the binary itself and about 14 ms through the plugin's launcher script (median, Apple M1 Pro).

## Tools without a hook

OpenCode, Codex and Cursor use dfw through MCP, which cannot block their own writes: there the gates are advice. The server refuses to pause or reopen a locked design, but an agent that also has a shell can run the command itself, and nobody is asked. See [OpenCode, Codex and Cursor](install.md#opencode-codex-and-cursor).

## What gets past the question

The question before a dfw command that records your decision is the same kind of guard rail, and so is the question before `dfw setup --binary`, which downloads the dfw program. In Claude Code both cover the Bash tool and the PowerShell tool (on by default on Windows), with `dfw.cmd` and the `& "...\dfw.cmd"` form. These forms run without a question and are recorded `cli`: a program name that holds a variable (`"$HOME/.local/bin/dfw"`), `eval`, `source`, a command piped into a shell, a second level of `sh -c`, an alias, a script, interpreter code, a substitution in the head of a `for` or in `[[ ]]`, any other program that starts dfw (`npx dfw`, `xargs`, `find -exec`), in PowerShell a command inside a string (`pwsh -c "dfw ..."`, `iex "dfw ..."`, `"$(dfw ...)"`), `dfw --% ...` and `& (Get-Command dfw)`, Copilot's PowerShell tool on Windows, and a tool the hook does not run for (a shell of another MCP server, Claude Code's Monitor tool before v2.1.314). `dfw config set`, `dfw comments resolve` and `dismiss`, and `dfw penpot import` are not asked about yet.

The download runs without a question in the same forms. Whoever starts it, it takes the program only from the project's own GitHub releases and checks it against the checksums there.

## dfw's own folder

The agent's file tools and visible shell writes may not change `config.json`, `engine-verified.json` or `bin/` in dfw's global folder (`DFW_HOME`, else `$XDG_CONFIG_HOME/dfw`, else `~/.config/dfw`); other files there (caches) stay writable. An interpreter or a shell form the gate does not read can still write them, and the agent can still run `dfw config set ... --global` itself.
