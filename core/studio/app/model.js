// @ts-check
// Pure model of the Studio canvas: which frames a page shows, in which rows, and the small text
// helpers around them. Functions of values only (javascript.md J3): no DOM, no Studio state, so
// tests/unit/studio-app-model.test.mjs imports them in Node.
import { PATH } from '#studio/shared/paths.js';
import { TEXT } from '#studio/shared/text.js';
import { BY_AGENT, SHOWN, STATUS, COMMENT_FILTER, SECTION_KIND, SYSTEM_SCREEN, PIN_FILTER, IDEA_STATUS } from '#studio/shared/enums.js';

/**
 * @typedef {{ id: string, label?: string, short?: string, width: number, height: number }} Breakpoint
 * @typedef {{ kind?: string, sentence?: string, special?: string, cost?: string, fits?: string, status?: string }} Idea
 * @typedef {{ id: string, label?: string, file: string, recommended?: boolean, idea?: Idea }} Variant
 * @typedef {{ id: string, title?: string, description?: string, variants?: Variant[], states?: string[], archived?: boolean }} Screen
 * @typedef {{ breakpoints: Breakpoint[], screens?: Screen[], states?: string[], flows?: import('./flow-graph.js').Flow[],
 *   brokenLinks?: { from: string, to: string, label?: string }[], themes?: string[], designFolder?: string }} Manifest
 * @typedef {{ title?: string, items?: string[] }} NoteGroup
 * @typedef {{ id: string, title: string, description?: string, system?: boolean, flow?: boolean, screens?: string[],
 *   notes?: NoteGroup[], sections?: { kind?: string, title?: string, breakpoint?: string, screens?: string[], states?: string[], notes?: NoteGroup[] }[] }} StudioPage
 * @typedef {{ manifest: Manifest, activeBps: string[] | null, activeStates: string[] | null, fullHeight: boolean, theme: string, ideas?: Record<string, string> }} ViewContext
 *   What the toolbar shows: shown breakpoints and states (null = all), full height, theme, the one idea shown of a screen.
 * @typedef {{ key: string, system?: boolean, screen: Screen | null, variant?: Variant, bp: Breakpoint | null, state?: string | null,
 *   file?: string, title: string, src: string, w: number, h: number, auto: boolean, crop?: boolean }} FrameSpec
 *   `auto`: the frame grows to its content; `crop`: it shows the top of the screen and fades out below
 * @typedef {{ title?: string | null, sub?: string | null, notes?: NoteGroup[] | null, frames: FrameSpec[] }} RowModel
 * @typedef {{ id: string, title: string, description: string, rows: RowModel[], flow?: boolean }} PageModel
 */

/** HTML-escape a value for innerHTML (javascript.md J4). */
export const esc = (/** @type {unknown} */ s) =>
  String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);

/** One-letter breakpoint tag of a frame title ("D", "T", "M"). */
export const bpShort = (/** @type {Breakpoint | null} */ bp) =>
  bp
    ? bp.short ||
      String(bp.label || bp.id)
        .charAt(0)
        .toUpperCase()
    : '';
/** The ideas of a screen: the variants that say how it works (design.json `variants[].idea`). */
export const ideasOf = (/** @type {Screen | null | undefined} */ s) =>
  (s?.variants || []).filter((v) => !!v.idea && typeof v.idea === 'object');
export const isChosen = (/** @type {Variant} */ v) => v.idea?.status === IDEA_STATUS.CHOSEN;
export const isSetAside = (/** @type {Variant} */ v) => v.idea?.status === IDEA_STATUS.SET_ASIDE;
/** Is there something to choose? Two open ideas or more, and none chosen. */
export function isUndecided(/** @type {Screen} */ s) {
  const ideas = ideasOf(s);
  return !ideas.some(isChosen) && ideas.filter((v) => !isSetAside(v)).length > 1;
}
/** The chosen idea of a screen, else its recommended variant, else its first; one set aside only when nothing else is left. */
export function primaryVariant(/** @type {Screen} */ s) {
  const all = s.variants || [];
  const left = all.filter((v) => !isSetAside(v));
  return left.find(isChosen) || left.find((v) => v.recommended) || left[0] || all[0];
}
/** The variant of a screen in the main rows: the idea picked in the toolbar, else [primaryVariant]. */
export const mainVariant = (/** @type {ViewContext} */ ctx, /** @type {Screen} */ s) =>
  ideasOf(s).find((v) => v.id === ctx.ideas?.[s.id]) || primaryVariant(s);
/**
 * The variant a link to `v` leads to. Nobody builds an idea that was set aside, so a link to its file leads
 * to what the screen shows instead, as on the Flow page; only who is in such an idea stays with its kind.
 */
export const linkedVariant = (
  /** @type {ViewContext} */ ctx,
  /** @type {Screen} */ s,
  /** @type {Variant} */ v,
  /** @type {Variant | null | undefined} */ from,
) => (isSetAside(v) && !(from && isSetAside(from)) ? mainVariant(ctx, s) : v);
/** The variants beside the main one: none when one idea was picked. */
const otherVariants = (/** @type {ViewContext} */ ctx, /** @type {Screen} */ s) =>
  ideasOf(s).some((v) => v.id === ctx.ideas?.[s.id]) ? [] : (s.variants || []).filter((v) => v !== primaryVariant(s));
export const bpShown = (/** @type {ViewContext} */ ctx, /** @type {string} */ id) => !ctx.activeBps || ctx.activeBps.includes(id);
export const activeBps = (/** @type {ViewContext} */ ctx) => ctx.manifest.breakpoints.filter((b) => bpShown(ctx, b.id));
/** States of a screen: its own list, else the manifest's. */
export const statesOf = (/** @type {Manifest} */ manifest, /** @type {Screen} */ s) =>
  s.states && s.states.length ? s.states : manifest.states || [];
export const shownStates = (/** @type {ViewContext} */ ctx, /** @type {string[]} */ list) =>
  ctx.activeStates ? list.filter((x) => ctx.activeStates.includes(x)) : list;
/**
 * The states, out of `list`, that a variant designs (the server reports `designedStates`: a
 * .when-/.unless- block or a data-state rule in the screen or its masters). An undesigned state
 * would draw the default screen again, so it gets no frame. Without the report: all of them.
 */
export const designedOf = (/** @type {Variant & { designedStates?: string[] }} */ v, /** @type {string[]} */ list) =>
  Array.isArray(v?.designedStates) ? list.filter((x) => v.designedStates?.includes(x)) : list;
/** The page that shows a screen: one where it is whole, else the Flow page (a window of its top). */
export const pageOfScreen = (/** @type {StudioPage[]} */ pages, /** @type {string} */ id) => {
  const on = pages.filter((p) => (p.screens || []).includes(id));
  return on.find((p) => !p.flow) || on[0];
};
/** Every state named by the manifest or a screen, once. */
export const allStates = (/** @type {Manifest} */ manifest) => [
  ...new Set([...(manifest.states || []), ...(manifest.screens || []).flatMap((s) => s.states || [])]),
];
export const screenById = (/** @type {Manifest} */ manifest, /** @type {string} */ id) => (manifest.screens || []).find((s) => s.id === id);

/** The project's design folder; the Studio serves it at `/design/` whatever its name is. */
export const designFolder = (/** @type {Manifest | null | undefined} */ manifest) => manifest?.designFolder || 'design';

/**
 * URL of a design file in a frame, with the theme and state as query parameters.
 * @param {string} file
 * @param {string | null | undefined} state
 * @param {string} theme
 */
export function frameSrc(file, state, theme) {
  const q = new URLSearchParams();
  if (theme) q.set('theme', theme);
  if (state) q.set('state', state);
  const qs = q.toString();
  return `/design/${file}${qs ? `?${qs}` : ''}`;
}

/** The word for a decided idea ("Chosen", "Not chosen"), else ''. */
export const ideaMark = (/** @type {Variant} */ v) => (isChosen(v) ? TEXT.ideaChosen : isSetAside(v) ? TEXT.ideaNotChosen : '');

/** The screens with ideas among `ids` (null: every screen that is not archived). */
export const ideaScreens = (/** @type {Manifest} */ manifest, /** @type {string[] | null | undefined} */ ids) =>
  (manifest.screens || []).filter((s) => ideasOf(s).length && !s.archived && (!ids || ids.includes(s.id)));

/**
 * The newest comment a user sent from the overview of the ideas for one screen (`target.idea`), answered by
 * the agent or not, while it is not settled: a later answer replaces an earlier one for good.
 * @param {any[]} comments
 * @param {string} screen
 */
export const ideaAnswer = (comments, screen) =>
  [comments.filter((c) => c.target?.idea && c.screen === screen).at(-1)].find((c) => ACTIVE.includes(c?.status)) || null;

/**
 * @param {ViewContext} ctx
 * @param {Screen} s
 * @param {Variant} v
 * @param {Breakpoint} bp
 * @param {string | null} state
 * @returns {FrameSpec}
 */
export function makeSpec(ctx, s, v, bp, state) {
  const multi = (s.variants || []).length > 1;
  return {
    key: [s.id, v.id, bp.id, state].filter(Boolean).join('::'),
    screen: s,
    variant: v,
    bp,
    state: state || null,
    file: v.file,
    title: [bpShort(bp), s.title || s.id, multi ? v.label || v.id : null, ideaMark(v), state].filter(Boolean).join(' · '),
    src: frameSrc(v.file, state, ctx.theme),
    w: bp.width,
    h: bp.height,
    auto: ctx.fullHeight,
  };
}

/** @returns {FrameSpec} */
export function systemSpec() {
  return {
    key: SYSTEM_SCREEN,
    system: true,
    screen: null,
    title: TEXT.label.designSystem,
    src: PATH.SYSTEM_PAGE,
    // Wide enough for the contents beside the page, and its text is still read at the width of a laptop.
    w: 1200,
    h: 900,
    auto: true,
    bp: null,
  };
}

/**
 * Resolve "screen" or "screen/variant" refs.
 * @param {Manifest} manifest
 * @param {string[] | undefined} list
 */
export function refs(manifest, list) {
  return (list || [])
    .map((r) => {
      const [sid, vid] = String(r).split('/');
      const s = screenById(manifest, sid);
      if (!s) return null;
      return { s, v: vid ? (s.variants || []).find((x) => x.id === vid) || null : null };
    })
    .filter(Boolean);
}

/**
 * Page model: { id, title, description, rows: [{ title, sub, notes, frames: [spec] }] }. A canvas page is
 * laid out like a design file: a page header, then ROWS of frames (one per breakpoint, a variants row, a
 * states row, or manifest-declared sections). A row may carry an annotations panel (spec notes).
 * @param {ViewContext} ctx
 * @param {StudioPage} page
 * @returns {PageModel}
 */
export function pageModel(ctx, page) {
  const m = ctx.manifest;
  if (page.system) {
    const folder = designFolder(m);
    return {
      id: page.id,
      title: page.title,
      description: page.description || `Foundations and components, generated from ${folder}/tokens and ${folder}/system/components.`,
      rows: [{ title: null, notes: page.notes || null, frames: [systemSpec()] }],
    };
  }
  const bps = activeBps(ctx);
  const primary = bps[0];
  const screens = page.screens.map((id) => screenById(m, id)).filter(Boolean);
  /** @type {RowModel[]} */
  const rows = [];
  if (page.flow && primary) {
    // One map at the first shown breakpoint (flow-layout.js places it): every screen is a window of its top.
    const frames = screens.map((s) => ({
      ...makeSpec(ctx, s, mainVariant(ctx, s), primary, null),
      title: s.title || s.id,
      auto: false,
      crop: true,
    }));
    const at = TEXT.flowAt(`${primary.label || primary.id} ${primary.width}`);
    return {
      id: page.id,
      title: page.title,
      description: [page.description, at].filter(Boolean).join(' '),
      rows: [{ frames }],
      flow: true,
    };
  }
  if (page.sections && page.sections.length) {
    for (const sec of page.sections) {
      const kind = sec.kind || (sec.breakpoint ? SECTION_KIND.BREAKPOINT : sec.states ? SECTION_KIND.STATES : SECTION_KIND.CUSTOM);
      const bpDecl = sec.breakpoint && m.breakpoints.find((b) => b.id === sec.breakpoint);
      if (kind === SECTION_KIND.BREAKPOINT && bpDecl && !bpShown(ctx, bpDecl.id)) continue;
      const bp = bpDecl || primary;
      if (!bp) continue;
      const list = sec.screens ? refs(m, sec.screens) : screens.map((s) => ({ s, v: null }));
      const frames = [];
      for (const { s, v } of list) {
        if (kind === SECTION_KIND.VARIANTS) {
          const vs = v ? [v] : otherVariants(ctx, s);
          for (const x of vs) frames.push(makeSpec(ctx, s, x, bp, null));
        } else if (kind === SECTION_KIND.STATES) {
          const sv = v || mainVariant(ctx, s);
          for (const st of designedOf(sv, shownStates(ctx, sec.states || statesOf(m, s)))) frames.push(makeSpec(ctx, s, sv, bp, st));
        } else frames.push(makeSpec(ctx, s, v || mainVariant(ctx, s), bp, null));
      }
      const defTitle =
        { breakpoint: `${bp.label || bp.id} ${bp.width}`, variants: TEXT.label.variants, states: TEXT.label.states }[kind] || '';
      rows.push({
        title: sec.title || defTitle,
        sub: kind === SECTION_KIND.BREAKPOINT ? `${bp.width} × ${bp.height}` : TEXT.atBreakpoint(`${bp.label || bp.id} ${bp.width}`),
        notes: sec.notes || null,
        frames,
      });
    }
  } else if (primary) {
    for (const bp of bps) {
      rows.push({
        title: `${bp.label || bp.id} ${bp.width}`,
        sub: `${bp.width} × ${bp.height}`,
        frames: screens.map((s) => makeSpec(ctx, s, mainVariant(ctx, s), bp, null)),
      });
    }
    const alt = screens.flatMap((s) => otherVariants(ctx, s).map((v) => makeSpec(ctx, s, v, primary, null)));
    const at = `${primary.label || primary.id} ${primary.width}`;
    if (alt.length)
      rows.push(
        alt.every((f) => f.variant?.idea)
          ? { title: TEXT.ideasRow, sub: TEXT.ideasSub(at), frames: alt }
          : { title: TEXT.label.variants, sub: TEXT.variantsSub(at), frames: alt },
      );
    if (allStates(m).length) {
      const st = screens.flatMap((s) =>
        designedOf(mainVariant(ctx, s), shownStates(ctx, statesOf(m, s))).map((x) => makeSpec(ctx, s, mainVariant(ctx, s), primary, x)),
      );
      const names = [...new Set(st.map((f) => f.state))];
      if (st.length)
        rows.push({
          title: TEXT.statesRow(names.join(' · ')),
          sub: TEXT.atBreakpoint(`${primary.label || primary.id} ${primary.width}`),
          frames: st,
        });
    }
  }
  if (page.notes?.length) {
    if (!rows.length) rows.push({ title: null, frames: [] });
    rows[0].notes = [...page.notes, ...(rows[0].notes || [])];
  }
  return {
    id: page.id,
    title: page.title,
    description: page.description || '',
    rows: rows.filter((r) => r.frames.length || r.notes?.length),
  };
}

/** Number of frames a page shows. */
export const frameCount = (/** @type {ViewContext} */ ctx, /** @type {StudioPage} */ page) =>
  pageModel(ctx, page).rows.reduce((n, r) => n + r.frames.length, 0);

/**
 * Annotations panel of a row.
 * @param {string | null | undefined} title
 * @param {string | null | undefined} sub
 * @param {NoteGroup[]} notes
 */
export function notesHtml(title, sub, notes) {
  return `<div class="notes">${title ? `<h3>${esc(title)}</h3>` : ''}${sub ? `<p class="nsub">${esc(sub)}</p>` : ''}${notes
    .map(
      (g) =>
        `<div class="ng">${g.title ? `<h4>${esc(g.title)}</h4>` : ''}<ul>${(g.items || []).map((i) => `<li>${esc(i)}</li>`).join('')}</ul></div>`,
    )
    .join('')}</div>`;
}

/**
 * Layout edit scope of a frame: resizing in the widest breakpoint writes the base rule; in a narrower
 * frame it writes inside @media (max-width: <frame width>px), so it applies there and below.
 * @param {Breakpoint[] | undefined} breakpoints
 * @param {{ bp?: Breakpoint | null } | null | undefined} f
 */
export function layoutScope(breakpoints, f) {
  const widest = Math.max(0, ...(breakpoints || []).map((b) => b.width || 0));
  if (!f?.bp || f.bp.width >= widest) return { maxWidth: 0, scope: '' };
  return { maxWidth: f.bp.width, scope: `≤${f.bp.width}px` };
}

/** Comment statuses that wait for the agent. */
/** @type {string[]} */
export const ACTIVE = [STATUS.OPEN, STATUS.ACKNOWLEDGED, STATUS.REOPENED];

/**
 * The value of an own key of a table, else undefined: a key from data never reaches an inherited
 * property such as "constructor" (security-privacy.md S4).
 * @template T
 * @param {Record<string, T>} table
 * @param {unknown} key
 * @returns {T | undefined}
 */
export const own = (table, key) => (typeof key === 'string' && Object.hasOwn(table, key) ? table[key] : undefined);

const STATUS_LABEL = TEXT.statusLabel;

/** A Studio comment not sent to the agent yet (the user sends the drafts with one button). */
export const isDraft = (/** @type {any} */ c) => c?.draft === true;

/**
 * Did the agent answer (or ask) and has the person said nothing since? An active comment whose last
 * thread line is the agent's and changed no status. It waits for the person, as a fixed one does.
 * `is_answered` in native/src/review/status.rs is the same rule (tests/fixtures/answered-comments.json).
 */
export function isAnswered(/** @type {any} */ c) {
  const last = Array.isArray(c?.thread) ? c.thread.at(-1) : null;
  return ACTIVE.includes(c?.status) && !isDraft(c) && last?.by === BY_AGENT && !last.status;
}

/** All the agent wrote since the person's last word, in an answered comment; else ''. */
export function agentSays(/** @type {any} */ c) {
  if (!isAnswered(c)) return '';
  const before = c.thread.findLastIndex((/** @type {any} */ t) => t.by !== BY_AGENT || t.status);
  return c.thread
    .slice(before + 1)
    .map((/** @type {any} */ t) => t.message)
    .join('\n\n');
}

/** Is the next move the agent's? */
export const waitsForAgent = (/** @type {any} */ c) => ACTIVE.includes(c?.status) && !isAnswered(c);

/** Is it the person's turn: a fix to look at, or an answer? */
export const waitsForPerson = (/** @type {any} */ c) => c?.status === STATUS.FIXED || isAnswered(c);

/** What a comment is shown as: its status, or one of the two that are derived. */
export const shownStatus = (/** @type {any} */ c) => (isDraft(c) ? SHOWN.DRAFT : isAnswered(c) ? SHOWN.ANSWERED : c?.status);

/** The person's reply on a comment that the agent has and was not given yet. */
const replyOnItsWay = (/** @type {any} */ c) => c?.status === STATUS.ACKNOWLEDGED && !isAnswered(c) && c.delivered === false;

/** Waiting for the agent to pick it up: sent, open or reopened (acknowledged means it has). */
const WAITING = [STATUS.OPEN, STATUS.REOPENED];

/**
 * Words for a comment's status, a draft first (plain text: esc() it for innerHTML). A sent open or
 * reopened comment says whether the agent has received it (`delivered`, from the comments route);
 * without that field (an older server) it shows its status.
 */
export function commentLabel(/** @type {any} */ c) {
  if (isDraft(c)) return TEXT.draftLabel;
  if (isAnswered(c)) return TEXT.answeredLabel;
  if (replyOnItsWay(c)) return TEXT.sentLabel;
  if (WAITING.includes(c?.status) && typeof c?.delivered === 'boolean') return c.delivered ? TEXT.receivedLabel : TEXT.sentLabel;
  return statusLabel(c?.status);
}

/** Can the user answer the agent on this comment? Sent and still with the agent. */
export const canReply = (/** @type {any} */ c) => !isDraft(c) && ACTIVE.includes(c?.status);

/** Words for a comment status (plain text: esc() it for innerHTML); an unknown status is shown as it is. */
export function statusLabel(/** @type {unknown} */ s) {
  return own(STATUS_LABEL, s) ?? String(s ?? '');
}

/** Does a comment show under a filter tab ("active", "fixed", "closed", "all")? */
export const inFilter = (/** @type {string} */ filter, /** @type {{ status: string }} */ c) =>
  filter === COMMENT_FILTER.ACTIVE
    ? waitsForAgent(c)
    : filter === COMMENT_FILTER.FIXED
      ? waitsForPerson(c)
      : filter === COMMENT_FILTER.CLOSED
        ? /** @type {string[]} */ ([STATUS.RESOLVED, STATUS.DISMISSED]).includes(c.status)
        : true;

/** Pin statuses per Pins setting: 'active' (open + to verify), 'all' (also closed) or 'off'. */
export const PIN_STATUSES = {
  [PIN_FILTER.ACTIVE]: [...ACTIVE, STATUS.FIXED],
  [PIN_FILTER.ALL]: [...ACTIVE, STATUS.FIXED, STATUS.RESOLVED],
  [PIN_FILTER.OFF]: [],
};

/**
 * The nearest step around a selected element that has a name: the component or the element with an id
 * it is part of. Null when the element has a name itself, or nothing around it has.
 * @param {{ own?: any, path?: { i: number | null, label: string, comp: string | null, id?: string | null }[] }} sel
 */
export const partOf = (sel) =>
  sel.own?.id || sel.own?.comp ? null : (sel.path || []).slice(0, -1).findLast((s) => s.comp || s.id) || null;

/** What a comment is on, as the Studio named it when it was written. */
export const targetName = (/** @type {{ target?: Record<string, any> }} */ { target: t }) =>
  t?.label || t?.dfwId || t?.selector || TEXT.areaTarget;

/**
 * The comments pinned on a frame, as the overlay needs them to place pins.
 * @param {{ id: string, status: string, screen?: string, variant?: string, state?: string | null, target?: { selector?: string, dfwId?: string } }[]} comments
 * @param {{ system?: boolean, screen?: { id: string } | null, variant?: { id: string } | null, state?: string | null }} f
 * @param {string[]} show statuses to show
 */
export function pinsOf(comments, f, show) {
  return comments
    .filter(
      (c) =>
        show.includes(c.status) &&
        (f.system
          ? c.screen === SYSTEM_SCREEN
          : f.screen && c.screen === f.screen.id && c.variant === f.variant?.id && (c.state || null) === (f.state || null)),
    )
    .map((c) => ({ id: c.id, n: Number(c.id.replace('fb_', '')), ...targetOf(c.target), status: c.status }));
}

/** What the overlay finds the element of a comment or of a selection by (target.js Target). */
export const targetOf = (/** @type {any} */ t) => ({
  selector: t?.selector,
  dfwId: t?.dfwId,
  text: t?.text,
  exact: t?.exact,
  instance: t?.instance,
});

/** Child -> parent layer index map of a layer tree (null for top-level layers). */
export function layerParents(/** @type {{ i: number, children: any[] }[]} */ tree) {
  /** @type {Map<number, number | null>} */
  const parents = new Map();
  const walk = (/** @type {{ i: number, children: any[] }[]} */ nodes, /** @type {number | null} */ p) =>
    nodes.forEach((n) => (parents.set(n.i, p), walk(n.children, n.i)));
  walk(tree, null);
  return parents;
}

/**
 * PNG file name of a screenshot: screen, variant, breakpoint, theme, state.
 * @param {{ system?: boolean, screen?: { id: string } | null, file?: string | null, variant?: { id: string } | null, bp?: { id: string } | null, state?: string | null }} f
 * @param {string} theme
 */
export const shotName = (f, theme) =>
  f.system
    ? 'design-system'
    : [f.screen?.id || f.file?.replace(/\.html$/, ''), f.variant?.id, f.bp?.id, theme, f.state]
        .filter(Boolean)
        .join('__')
        .replace(/\//g, '__');
