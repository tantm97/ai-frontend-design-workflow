// @ts-check
// Every sentence the Studio shows the user in a toast, a status or a hint, defined once
// (docs/conventions/javascript.md J14). A sentence with values is a function. Static markup
// labels stay in app.html. English only; a translation would replace this one file. The text
// names "the AI", never a product: dfw works with any coding agent (AGENTS.md rule 10).

import { STATUS } from './enums.js';

/** @param {number} n */
const plural = (n) => (n === 1 ? '' : 's');

export const TEXT = Object.freeze({
  // Comments
  draftSaved: (/** @type {string} */ n) => `Draft #${n} saved · press Send to AI when you are done.`,
  draftLabel: 'Draft · not sent yet',
  sendButton: (/** @type {number} */ drafts) => (drafts ? `Send to AI (${drafts})` : 'Send to AI'),
  sentListening: (/** @type {number} */ n) => `Sent ${n} comment${plural(n)} to the AI.`,
  sentWorking: (/** @type {number} */ n) =>
    `Sent ${n} comment${plural(n)}. The AI is still working on earlier comments; it gets these when it is done.`,
  sentQueued: 'Saved and queued. The AI is not listening right now; it gets them with your next message.',
  noDrafts: 'No drafts to send.',
  /** Markup: `<b>` names the state (studio-ui.md U1). */
  listeningHtml: '<b>The AI is listening.</b> Sent comments wake it at once.',
  workingHtml: '<b>The AI is working on your comments.</b> It listens again when it is done; new comments wait for it.',
  notListeningHtml:
    '<b>The AI is not listening.</b> Your comments are saved. Ask the AI to listen to Studio comments (or send any message) and they reach it at once.',
  /** What the Copy button puts on the clipboard, for the user to paste to the agent. */
  listenRequest: 'Listen to my Studio comments.',
  copiedRequest: 'Copied. Paste it to the AI.',
  copyFailed: (/** @type {string} */ text) => `Could not copy. Send the AI: ${text}`,
  sentLabel: 'Sent · waiting for the AI',
  answeredLabel: 'Answered · your turn',
  receivedLabel: 'Received by the AI',
  replyButton: 'Reply',
  replyPlaceholder: 'Your answer (sent to the AI at once)',
  agentWorking: (/** @type {string} */ n) => `The AI is working on #${n}.`,
  agentFixed: (/** @type {string} */ n) => `The AI fixed #${n}: please verify (Comments → To verify).`,
  agentAnswered: (/** @type {string} */ n) => `The AI answered #${n}: your turn (Comments → To verify).`,
  newRound: 'New review round started.',
  screenNotOnPage: 'That screen is not on any page.',
  frameNotVisible: 'That frame is not visible (check breakpoints and States).',
  statusLabel: Object.freeze({
    [STATUS.OPEN]: 'Open · waiting for the AI',
    [STATUS.ACKNOWLEDGED]: 'AI is working',
    [STATUS.REOPENED]: 'Reopened · waiting for the AI',
    [STATUS.FIXED]: 'Fixed · please verify',
    [STATUS.RESOLVED]: 'Resolved',
    [STATUS.DISMISSED]: 'Dismissed',
  }),
  resolveButton: 'Looks right · resolve',
  settlesButton: 'That settles it · resolve',
  settledInStudio: 'The answer settles it.',
  reopenButton: 'Not yet · reopen',
  dismissButton: 'Dismiss',
  reopenAgainButton: 'Reopen',
  verifiedInStudio: 'Verified in studio.',
  reasonPlaceholder: 'Why? (sent to the AI)',
  reasonSend: 'Send',
  composerTarget: (/** @type {string} */ where, /** @type {string} */ target) => `${where} → ${target}`,
  // Ideas
  ideasTitle: 'Which idea is the right one?',
  ideasChosenTitle: 'The ideas',
  ideasLead: 'Each one works in its own way. Try them, then choose one. Colours and type come after that, for the idea you choose.',
  ideasChosenLead: 'You chose one. The others stay here, and you can still take another.',
  ideaKind: Object.freeze({ familiar: 'Close to the usual', different: 'Another way', bold: 'Bold' }),
  ideaRecommended: 'Recommended',
  ideaChosen: 'Chosen',
  ideaNotChosen: 'Not chosen',
  ideasNotChosen: (/** @type {number} */ n) => `Not chosen (${n})`,
  ideasNew: (/** @type {number} */ n) => (n === 1 ? '1 new idea' : `${n} new ideas`),
  ideaSpecial: 'What is special',
  ideaCost: 'What it costs',
  ideaFits: 'For whom',
  ideaChoose: 'Choose this one',
  ideaTry: 'Try it',
  ideaTryHint: (/** @type {string} */ name) => `Try ${name} full-window`,
  ideaChooseHint: (/** @type {string} */ name) => `Choose ${name}`,
  ideaNoteLabel: 'Something to change, or to take from another idea? (optional)',
  ideaOtherTitle: 'None of them yet?',
  ideaOtherChosenTitle: 'Something else after all?',
  ideaOtherLead: 'Combine two, or ask for other ones.',
  ideaOtherButton: 'Ask for something else',
  ideaOtherLabel: 'What do you like, and what is missing?',
  ideaOtherPlaceholder: 'The room of the first with the talk of the second. Or: three other ones, calmer.',
  ideaSend: 'Send to AI',
  /** The comment the AI gets; `note` is what the user wrote. */
  ideaChoice: (/** @type {string} */ name, /** @type {string} */ note) => `I choose the idea "${name}".${note ? ` ${note}` : ''}`,
  ideaOther: (/** @type {string} */ note) => `About the ideas: ${note}`,
  ideaSent: (/** @type {string} */ status) => `Your choice. ${status}`,
  ideaAsked: (/** @type {string} */ status) => `Your answer. ${status}`,
  ideaAnswered: 'The AI answered: read it below what you sent.',
  ideaAgentSays: 'The AI says',
  ideaReplyLabel: 'Your reply',
  ideaCompare: 'Side by side',
  ideaCanvas: 'All on the canvas',
  ideaOption: (/** @type {string} */ name, /** @type {string} */ status) => (status ? `${name} (${status})` : name),
  themesLater: 'Themes come after the idea: looks for the one you choose',
  ideasRow: 'Ideas',
  ideasSub: (/** @type {string} */ at) => `The other ideas at ${at}`,
  // Canvas and toolbar
  zoom: (/** @type {number} */ z) => `${Math.round(z * 100)}%`,
  dims: (/** @type {number} */ w, /** @type {number} */ h) => `${Math.round(w)} × ${Math.round(h)}`,
  /** @param {boolean} all @param {string[]} on */
  fitWidth: 'Fit width',
  allBreakpoints: 'All breakpoints',
  breakpointCount: (/** @type {number} */ n) => `${n} breakpoints`,
  manifestInferred: 'manifest inferred',
  /** The product name when design.json names none. */
  defaultProduct: 'Design Studio',
  // Canvas rows; `at` is a breakpoint name and width ("Desktop 1440")
  flowAt: (/** @type {string} */ at) => `Shown at ${at}.`,
  atBreakpoint: (/** @type {string} */ at) => `at ${at}`,
  variantsSub: (/** @type {string} */ at) => `Alternatives at ${at}`,
  statesRow: (/** @type {string} */ names) => `States (${names})`,
  statesSummary: (all, on) => `States: ${all ? 'all' : !on.length ? 'off' : on.length <= 2 ? on.join(', ') : on.length}`,
  // Pins
  pinTitle: (/** @type {string} */ n, /** @type {string} */ status) => `Comment #${n} · ${status}`,
  pinLabel: (/** @type {string} */ n, /** @type {string} */ text) => `Comment ${n}: ${text}`,
  pinsHidden: 'Comment pins hidden (Shift+C shows them).',
  pinsAll: 'Showing every pin, closed comments too.',
  pinsActive: 'Showing pins of open and to-verify comments.',
  pinsMenu: Object.freeze({ active: 'Pins: open', all: 'Pins: all', off: 'Pins: off' }),
  // Agent presence
  agentLabel: (/** @type {boolean} */ editing, /** @type {string} */ what, /** @type {string} */ more) =>
    `AI ${editing ? 'is editing' : 'changed'} ${what}${more}`.trim(),
  agentWholeFrame: 'this frame',
  // Present
  nothingToPresent: 'Nothing to present on this page.',
  noScreen: (/** @type {string} */ id) => `No screen "${id}".`,
  linkNotAScreen: (/** @type {string} */ to) => `Link target is not a screen in design.json: ${to}`,
  screenNotShown: (/** @type {string} */ name) => `${name} is not shown with the current breakpoints.`,
  noFullscreen: 'Fullscreen is not available here.',
  // Flow page
  flowGroup: 'On its own: no link from the screens above',
  flowAlone: 'Without links',
  /** What stands before the shared links: the screens that have them. */
  flowShared: (/** @type {number} */ n, /** @type {number} */ of) => (n >= of ? 'From every screen' : `From ${n} of ${of} screens`),
  flowSharedHint: (/** @type {string} */ label, /** @type {string} */ screen) =>
    `${label ? `“${label}” leads` : 'Leads'} to ${screen}. Not drawn from each screen.`,
  /** Under the name of a screen no line leads to. */
  flowFromMenu: 'from the menu',
  flowBroken: (/** @type {number} */ n) => `${n} broken link${plural(n)}`,
  flowBrokenLink: (/** @type {string} */ label) => (label ? `“${label}” leads to` : 'leads to'),
  flowNoScreen: 'no such screen',
  flowLine: (/** @type {string} */ from, /** @type {string} */ to, /** @type {string[]} */ labels) =>
    [`${from} → ${to}`, ...labels].join('\n'),
  // Play
  play: 'Play',
  playHint: (/** @type {string} */ name) => `Click through the design from ${name}`,
  playFromHere: 'Play from here',
  playHere: 'You are here',
  playPlaces: (/** @type {number} */ n) => `Go to (${n})`,
  playNoPlaces: 'No link leads on',
  playSeen: 'seen',
  playAuto: 'Walk by itself',
  playPause: 'Pause',
  playEnd: 'The walk ends here: no link leads to a screen it has not seen.',
  // Screenshots
  shootCount: (/** @type {number} */ n) => `${n} frame${plural(n)} · shown breakpoints/states`,
  allScreens: 'All screens',
  shootButton: (/** @type {number} */ n) => `Screenshot ${n}`,
  noScreenToShoot: 'No screen to screenshot.',
  shooting: (/** @type {number} */ n) => `Screenshotting ${n} screen${plural(n)}…`,
  shot: (/** @type {number} */ ok, /** @type {number} */ all, /** @type {string} */ dir, /** @type {string | null} */ failed) =>
    `${ok}/${all} PNG saved${dir ? ` in ${dir}` : ''}${failed ? ` · failed: ${failed}` : ''}`,
  shootNeedsNewServer: 'Screenshot needs a newer Studio server: run "dfw studio stop" then "dfw studio start", and reload.',
  shootFailed: (/** @type {string} */ why) => `Screenshot failed: ${why}`,
  // Edits
  saved: (/** @type {string} */ label, /** @type {string} */ file, /** @type {number} */ line) =>
    `${label ? `${label}. ` : ''}Saved to ${file}:${line}  (⌘Z to undo)`,
  noChange: 'No change.',
  undid: (/** @type {string} */ op, /** @type {string} */ file) => `Undid ${op} edit in ${file}.`,
  onlyTextOnly: 'Only text-only elements can be edited in place.',
  noText: 'This element has no text to edit.',
  needsIdToEdit: 'Give this element a data-dfw-id to edit it in place, or leave a comment.',
  // Layout edits (inside a frame)
  widthHandle:
    'Drag to resize the width (snaps to grid columns, size tokens or percentages). Alt+Shift+Left/Right. Double-click: back to auto',
  minHeightHandle: 'Drag to set a min-height (snaps to spacing/size tokens). Alt+Shift+Up/Down. Double-click: back to auto',
  noSizeTokens: 'No size tokens to snap to.',
  needsIdToMove: 'Select an element with a data-dfw-id to move or resize it.',
  onlyFlexGridChildren: 'Only children of a flex or grid container can be reordered.',
  alreadyFirst: 'Already the first item.',
  alreadyLast: 'Already the last item.',
  spanOf: (/** @type {number} */ span, /** @type {number} */ of) => `span ${span} / ${of}`,
  tokenSize: (/** @type {string} */ name, /** @type {number} */ px) => `${name} · ${px}px`,
  movedInto: (/** @type {string} */ id) => `Moved into ${id}`,
  moved: (/** @type {string} */ position, /** @type {string} */ id) => `Moved ${position} ${id}`,
  resetToAuto: (/** @type {string | null} */ prop) => (prop ? `${prop} reset to auto` : 'Size reset to auto'),
  alreadyAt: (/** @type {string} */ label) => `Already ${label}.`,
  elementNotFound: (/** @type {string} */ what) => `Element ${what} not found in this frame.`,
  layoutConflict: (/** @type {string} */ id, /** @type {string} */ prop, /** @type {string | null} */ by) =>
    `Saved, but ${id} did not change: ${by ? `"${by}"` : 'another rule'} still sets ${prop}${by === 'style attribute' ? '' : ' with higher priority'}. ` +
    `Remove ${prop} there (or ask the AI), then resize again.`,
  // Live review (in the running app)
  liveToggleTitle: (/** @type {string} */ shortcut) => `Comment on an element${shortcut ? ` (${shortcut})` : ''}`,
  liveSent: (/** @type {string} */ n) => `Sent to AI · comment #${n}`,
  liveNotSent: (/** @type {string} */ why) => `Not sent: ${why}`,
  liveBarLabel: 'dfw review',
  liveCommentLabel: 'Comment for the AI',
  liveCommentPlaceholder: 'What should change?',
  noSourceMap: (/** @type {string} */ tag) => `${tag} (no source map: dfw inspector setup)`,
  /** Modifier key names of a shortcut label, on a Mac and elsewhere. */
  keyNames: Object.freeze({
    mac: Object.freeze({ ctrl: 'Ctrl', alt: 'Option', shift: 'Shift', meta: 'Cmd' }),
    other: Object.freeze({ ctrl: 'Ctrl', alt: 'Alt', shift: 'Shift', meta: 'Meta' }),
  }),
  // Comments list and pins
  nothingHere: 'Nothing here.',
  showOnCanvas: (/** @type {string} */ n) => `Show comment #${n} on the canvas`,
  areaTarget: '(area)',
  openComments: 'Open comments',
  // Frames and pages
  frameTitleHint: (/** @type {string} */ title) => `${title} (double-click to present)`,
  openInNewTab: 'Open in new tab',
  pageInAllHint: 'Click: go to this section · Double-click: open the page alone',
  // Layers
  layersNoSelection: 'Select a frame or an element to see its layers.',
  layersLoading: 'Loading layers…',
  layersNone: 'No layers (add data-dfw-id to elements).',
  /** A whole page, by the name of its shell. */
  wholePage: (/** @type {string} */ name) => (name ? `${name}, the whole page` : 'the whole page'),
  outOfSight: (/** @type {string} */ name) => `${name} (scrolled out of sight)`,
  commentOn: (/** @type {string} */ name, /** @type {string | undefined} */ within) => (within ? `${name}, in ${within}` : name),
  partOf: (/** @type {string} */ name) => `part of ${name}`,
  stackLabel: 'Select',
  selectIt: (/** @type {string} */ name) => `Select ${name}`,
  pathLabel: 'Where the selection is',
  // Inspector (markup: the caller puts it in innerHTML as is)
  inspectorHelpHtml:
    'Click a frame title to select a frame, click inside a frame to select an element, a click on the empty ground selects nothing. Double-click text to edit it. Press <kbd>?</kbd> for shortcuts.',
  /** @type {(folder: string) => string} */
  systemFrameHtml: (folder) =>
    `Generated from ${folder}/system/ and the tokens. Edit masters in <code>${folder}/system/components/</code>.`,
  /** @param {string} scopeHtml the breakpoint scope, already escaped, or '' */
  layoutHelpHtml: (scopeHtml) =>
    'Layout: drag to reorder among flex/grid siblings or into an empty flex/grid container (<kbd>Alt</kbd>+arrows); ' +
    'drag the handles to resize (<kbd>Alt</kbd><kbd>Shift</kbd>+arrows), snapped to grid columns or tokens' +
    `${scopeHtml ? `. Resizes here apply at ${scopeHtml}` : ''}. Double-click a handle or press <kbd>Alt</kbd><kbd>Shift</kbd><kbd>0</kbd> to reset.`,
  layoutResetTitle: (/** @type {string} */ scope) =>
    `Remove this element's Studio layout rule${scope ? ` at ${scope}` : ''} (back to the screen's own layout)`,
  layoutReset: (/** @type {string} */ scope) => `Reset size to auto${scope ? ` (${scope})` : ''}`,
  editText: 'Edit text',
  orDoubleClick: 'or double-click it',
  goToMaster: 'Go to master',
  inside: 'inside',
  emptyValue: '(empty)',
  /** The marks on what plays or moves in a frame (overlay/media.js). */
  media: Object.freeze({ sound: 'Sound', film: 'Film', moving: 'Moving picture' }),

  /** Short labels: field names, menu rows, buttons. */
  label: Object.freeze({
    designSystem: 'Design System',
    prototype: 'Prototype',
    variants: 'Variants',
    states: 'States',
    frame: 'Frame',
    screen: 'Screen',
    variant: 'Variant',
    breakpoint: 'Breakpoint',
    state: 'State',
    file: 'File',
    element: 'Element',
    tag: 'Tag',
    size: 'Size',
    role: 'Role',
    component: 'Component',
    none: 'none',
    default: 'default',
    all: 'All',
    allPages: 'All pages',
    close: 'Close',
    comment: 'Comment',
    cancel: 'Cancel',
  }),
});
