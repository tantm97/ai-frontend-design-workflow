# Handoff: {{product}} design {{version}}

- Approved design: {{version}} (sha256 starts with `{{hash}}`, approved {{approvedAt}}). `dfw verify-snapshot {{version}}` says whether its files are as they were approved and prints the folder that has them; the paths below are relative to that folder.
- Stack: {{stack}}
- Breakpoints: {{breakpoints}}
- Rule: the app must match the approved design. Any material visual deviation needs user approval (dfw reopen) before it ships.

## 1. Screens
| Screen | Title | Approved variant (source of truth) | Route / location in app |
|---|---|---|---|
{{screens}}

## 2. Components
{{components}}

## 3. Tokens
{{tokens}}

## 4. Behavior the design does not show (TODO, confirm with the user)
- Validation rules and messages:
- Loading states and skeletons:
- Empty states:
- Error states and recovery:
- Keyboard interaction and focus order:
- Permissions per role:
- Real-time updates, pagination, sorting, filtering:

## 5. Responsive rules
TODO: what changes between breakpoints (navigation, tables, density).

## 6. Assets
TODO: logos, icons (library + license), images, fonts (license, hosting).{{media}}

## 7. Acceptance criteria
- Visual: each screen at each breakpoint matches design {{version}} in `design/` (`dfw verify --screens <ids> --url <address of the app>` compares them and changes no phase).
- Accessibility: WCAG 2.2 AA; no MUST findings from dfw check.
- Tokens: no hard-coded colors/sizes outside the token outputs.
- Interactions listed in section 4 implemented and tested.

## 8. For the implementation
Filled by whoever writes the code, in the project's own process; dfw needs none of it.

- Map each design component to an existing component of the codebase (reuse first) or a new one, with every state the design has: default, hover, focus-visible, active, disabled, loading, empty, error. Props mirror the design system's explicit variants.
- Generate the platform's tokens from the DTCG file (Style Dictionary or the stack guide's way), or map its names to the existing theme. No raw values in components.
- When the design cannot be built as drawn, do not improvise a new look: say what differs, propose the closest option and ask the user. A material change goes through `dfw reopen`.
- When the app runs, `dfw verify --screens <ids> --url <address of the app>` compares it with this version.

| Design component | Implementation (existing/new, path) | States to implement |
|---|---|---|
| | | |

| Token group | Implementation target (CSS vars / theme object / Tailwind theme / SCSS) | Notes |
|---|---|---|
| color | | |
| font | | |
| space | | |
| radius | | |

## 9. Review history
Resolved review comments for this version:
{{resolved}}
