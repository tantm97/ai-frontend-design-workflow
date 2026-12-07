Hook payloads for tests/smoke/user-flow.test.mjs, one per event. `{{PROJECT}}` stands for the
absolute project path; the test fills it into every string value (JSON-escaped, so a Windows path
keeps its backslashes). The Claude shapes follow native/tests/hot.rs; the Copilot ones the camelCase
payload hot.rs sends with `--host copilot` (`toolName`, `toolArgs` as a JSON string with a path
relative to `cwd`). `broken.json` is not JSON on purpose: a hook must fail open on it.
