// @ts-check
// Ideas: how a screen works, beside its themes (how it looks). The Idea switch of the top bar, and
// the overview that shows the ideas of a page side by side with what the user chooses by. A choice
// is a comment that goes to the agent at once; the Studio changes nothing in the design and
// approves nothing.
import {
  agentSays,
  bpShown,
  commentLabel,
  esc,
  frameSrc,
  ideaAnswer,
  ideaMark,
  ideaScreens,
  ideasOf,
  isChosen,
  isSetAside,
  isUndecided,
  makeSpec,
  own,
} from './model.js';
import { $, $$, P, S, currentPage, screenById, viewContext, ui } from './state.js';
import { rebuildKeepCam, setPage } from './frames.js';
import { sendComment, sendReply } from './comments.js';
import { IDEA_ASK, IDEA_VIEW, KEY } from '#studio/shared/enums.js';
import { TEXT } from '#studio/shared/text.js';

/** From this window width down the Studio is one column, and a preview shows the phone only (app.css). */
const NARROW = 600;
/** The screens whose ideas do not open by themselves (again): the user closed them, or was writing when they came. */
const quiet = new Set();
/** The ideas the user had before them, as `<screen>/<idea>`: the mark beside the switch counts the others. */
const seen = new Set();
/**
 * A form on a card: the idea it chooses (or '' for "something else") of a screen, or the comment whose
 * answer by the agent it replies to, and its text.
 * @typedef {{ screen: string, idea: string, text: string, reply?: string }} Form
 */
/** The form that is open. */
let form = /** @type {Form | null} */ (null);
/** What the overview shows now, to leave it alone (and its previews loaded) while nothing changed. */
let shown = '';

/** The screens with ideas on the page shown. */
const onPage = () => {
  const page = currentPage();
  return S.manifest && page ? ideaScreens(S.manifest, page.all ? null : page.screens) : [];
};

/** Is the user reading or writing? The box of a pin, the menu of what lies under the pointer, a comment, a reply, a field of the inspector, text on the canvas (focus in a frame), or Present. */
const isBusy = () =>
  P.open ||
  !!S.pop ||
  $('#pick-menu').matches(':popover-open') ||
  !$('#composer').hidden ||
  !!document.activeElement?.matches('input, textarea, select, iframe, [contenteditable]') ||
  $$('textarea').some((t) => t.offsetParent && t.value);

/** The Idea switch, the Theme switch beside it, and the overview; after every rebuild of the canvas. On the Flow page, the map, the overview opens only when asked for. */
export function renderIdeas() {
  const screens = onPage();
  const open = screens.filter(isUndecided);
  const asks = !!open.length;
  if (!screens.length) S.compare = false;
  else if (asks && !S.compare && !currentPage()?.flow && !open.some((s) => quiet.has(s.id))) {
    if (isBusy()) hush(open);
    else S.compare = true;
  }
  $('#idea-wrap').hidden = !screens.length;
  const themes = S.manifest?.themes || [];
  // While the ideas are open both switches are there, so that the user sees what comes next.
  $('#theme-wrap').hidden = !themes.length && !asks;
  $('#theme').disabled = !themes.length;
  $('#theme-wrap').title = themes.length ? '' : TEXT.themesLater;
  renderSwitch(screens);
  renderCompare(screens, asks);
  renderNew(screens);
}

const hush = (/** @type {import('./model.js').Screen[]} */ screens) => screens.forEach((s) => quiet.add(s.id));

/** The mark beside the switch: ideas that came while the overview was closed. */
function renderNew(/** @type {import('./model.js').Screen[]} */ screens) {
  const all = screens.flatMap((s) =>
    ideasOf(s)
      .filter((v) => !isChosen(v) && !isSetAside(v))
      .map((v) => `${s.id}/${v.id}`),
  );
  if (S.compare) for (const id of all) seen.add(id);
  const count = all.filter((id) => !seen.has(id)).length;
  const mark = $('#idea-new');
  mark.hidden = !count;
  // Written on a change only: it is a live region.
  const text = count ? TEXT.ideasNew(count) : '';
  if (mark.textContent !== text) mark.textContent = text;
}

function renderSwitch(/** @type {import('./model.js').Screen[]} */ screens) {
  const picked = screens.find((s) => ideasOf(s).some((v) => v.id === S.ideas[s.id]));
  const now = S.compare ? IDEA_VIEW.COMPARE : picked ? `${picked.id}/${S.ideas[picked.id]}` : IDEA_VIEW.CANVAS;
  const option = (/** @type {string} */ value, /** @type {string} */ label) =>
    `<option value="${esc(value)}" ${value === now ? 'selected' : ''}>${esc(label)}</option>`;
  const groups = screens.map((s) => {
    const list = ideasOf(s)
      .map((v) => option(`${s.id}/${v.id}`, TEXT.ideaOption(v.label || v.id, ideaMark(v).toLowerCase())))
      .join('');
    return screens.length > 1 ? `<optgroup label="${esc(s.title || s.id)}">${list}</optgroup>` : list;
  });
  $('#idea').innerHTML = option(IDEA_VIEW.COMPARE, TEXT.ideaCompare) + groups.join('') + option(IDEA_VIEW.CANVAS, TEXT.ideaCanvas);
}

/** A choice in the switch. */
function pick(/** @type {string} */ value) {
  if (value === IDEA_VIEW.COMPARE) {
    S.compare = true;
    return renderIdeas();
  }
  leave();
  // The idea is the last part: the id of a screen may hold a slash.
  const at = value.lastIndexOf('/');
  S.ideas = value === IDEA_VIEW.CANVAS ? {} : { [value.slice(0, at)]: value.slice(at + 1) };
  rebuildKeepCam();
  ui.zoomToFit({ initial: true });
}

/** The overview closes and does not open again by itself; the mark beside the switch tells of new ideas. */
function leave() {
  hush(onPage());
  S.compare = false;
}

/** From the overview to the canvas; an open form closes first. */
export function closeCompare() {
  if (form) return closeForm();
  leave();
  renderIdeas();
}

/** The canvas shows this variant of a screen (a comment or a link leads to it): the overview closes, and the idea is the one shown. */
export function showIdea(/** @type {string} */ screen, /** @type {string} */ variant) {
  if (S.compare) {
    leave();
    renderIdeas();
  }
  if (!ideasOf(screenById(screen)).length) return;
  if (!S.ideas[screen] || S.ideas[screen] === variant) return;
  S.ideas = {};
  rebuildKeepCam();
}

// ---------------------------------------------------------------- the overview

/** The widest and the narrowest breakpoint: what a preview shows. */
function previewBps() {
  const all = [...S.manifest.breakpoints].sort((a, b) => b.width - a.width);
  return all.length > 1 ? [all[0], all[all.length - 1]] : all;
}

/** What became of what the user sent, and the words of the agent with the way to reply; renderAnswer fills them. */
const ANSWER =
  `<p class="idea-sent" role="status"></p><div class="idea-answer"><h4>${TEXT.ideaAgentSays}</h4><p class="idea-says" role="status"></p>` +
  `<button type="button" class="ghost" data-reply>${TEXT.replyButton}</button></div>`;

/** One idea: preview, what the user chooses by, and the two buttons. */
function cardHtml(/** @type {import('./model.js').Screen} */ s, /** @type {import('./model.js').Variant} */ v) {
  const idea = v.idea || {};
  const name = v.label || v.id;
  const frames = previewBps()
    .map(
      (b, i) =>
        `<div class="idea-frame" data-i="${i}" data-w="${b.width}" style="flex-grow:${b.width / b.height};aspect-ratio:${b.width}/${b.height}">` +
        `<iframe src="${esc(frameSrc(v.file, null, S.theme))}" data-file="${esc(v.file)}" title="${esc(`${name}, ${b.label || b.id}`)}"` +
        ` loading="lazy" tabindex="-1" style="width:${b.width}px;height:${b.height}px"></iframe></div>`,
    )
    .join('');
  const kind = own(TEXT.ideaKind, idea.kind);
  const mark = ideaMark(v);
  const marks = [
    mark ? `<span class="idea-mark${isChosen(v) ? ' on' : ''}">${esc(mark)}</span>` : '',
    v.recommended && !mark ? `<span class="idea-mark rec">${TEXT.ideaRecommended}</span>` : '',
    kind ? `<span>${esc(kind)}</span>` : '',
  ].join('');
  const facts = [
    [TEXT.ideaSpecial, idea.special],
    [TEXT.ideaCost, idea.cost],
    [TEXT.ideaFits, idea.fits],
  ]
    .filter(([, text]) => text)
    .map(([label, text]) => `<div><dt>${label}</dt><dd>${esc(text)}</dd></div>`)
    .join('');
  const choose = isChosen(v)
    ? ''
    : `<button type="button" class="primary" data-choose aria-label="${esc(TEXT.ideaChooseHint(name))}">${TEXT.ideaChoose}</button>`;
  return (
    `<li class="idea${isChosen(v) ? ' chosen' : ''}" data-screen="${esc(s.id)}" data-idea="${esc(v.id)}">` +
    `<div class="idea-shots" aria-hidden="true" data-try>${frames}</div>` +
    `<div class="idea-text"><p class="idea-marks">${marks}</p><h3>${esc(name)}</h3>` +
    `${idea.sentence ? `<p class="idea-sentence">${esc(idea.sentence)}</p>` : ''}<dl>${facts}</dl></div>` +
    `${ANSWER}<div class="idea-actions">${choose}<button type="button" class="ghost" data-try aria-label="${esc(TEXT.ideaTryHint(name))}">${TEXT.ideaTry}</button></div></li>`
  );
}

/** The ideas of one screen, those set aside folded below, and the answer "none of them". */
function screenHtml(/** @type {import('./model.js').Screen} */ s, /** @type {boolean} */ titled) {
  const ideas = ideasOf(s);
  const list = (/** @type {import('./model.js').Variant[]} */ vs) => `<ul class="idea-list">${vs.map((v) => cardHtml(s, v)).join('')}</ul>`;
  const aside = ideas.filter(isSetAside);
  const otherTitle = ideas.some(isChosen) ? TEXT.ideaOtherChosenTitle : TEXT.ideaOtherTitle;
  return (
    `<section class="idea-screen" data-screen="${esc(s.id)}">${titled ? `<h2>${esc(s.title || s.id)}</h2>` : ''}${list(ideas.filter((v) => !isSetAside(v)))}` +
    `<div class="idea-other" data-screen="${esc(s.id)}" data-idea=""><div class="idea-text"><h3>${otherTitle}</h3><p>${TEXT.ideaOtherLead}</p></div>` +
    `${ANSWER}<div class="idea-actions"><button type="button" class="ghost" data-choose>${TEXT.ideaOtherButton}</button></div></div>` +
    `${aside.length ? `<details class="idea-aside"><summary>${TEXT.ideasNotChosen(aside.length)}</summary>${list(aside)}</details>` : ''}</section>`
  );
}

function renderCompare(/** @type {import('./model.js').Screen[]} */ screens, /** @type {boolean} */ asks) {
  const opens = S.compare && $('#ideas').hidden;
  $('#ideas').hidden = !S.compare;
  document.body.classList.toggle('comparing', S.compare);
  if (!S.compare) {
    // The previews are documents: gone with the overview.
    shown = '';
    $('#ideas-body').replaceChildren();
    return;
  }
  $('#ideas-title').textContent = asks ? TEXT.ideasTitle : TEXT.ideasChosenTitle;
  $('#ideas-lead').textContent = asks ? TEXT.ideasLead : TEXT.ideasChosenLead;
  const html = screens.map((s) => screenHtml(s, screens.length > 1)).join('');
  if (html !== shown) {
    shown = html;
    const restore = keepPlace();
    $('#ideas-body').innerHTML = html;
    screens.forEach(renderAnswer);
    restore();
    for (const el of $$('.idea-frame', $('#ideas-body'))) sizes.observe(el);
  } else screens.forEach(renderAnswer);
  // The keys scroll it from now on (not behind Present, which closes onto it).
  if (opens && !P.open) $('#ideas').focus({ preventScroll: true });
}

/**
 * Before the cards are written again: what puts back the lists that were unfolded, the form, the focus and
 * the place on the page.
 */
function keepPlace() {
  const body = $('#ideas-body');
  const place = $('#ideas').scrollTop;
  const unfolded = $$('.idea-screen', body).map((el) => !!$('.idea-aside[open]', el) && el.dataset.screen);
  const el = /** @type {HTMLElement | null} */ (body.contains(document.activeElement) ? document.activeElement : null);
  const box = /** @type {HTMLElement | null} */ (el?.closest('[data-idea]') || null);
  const at = { screen: box?.dataset.screen || '', idea: box?.dataset.idea || '' };
  const list = /** @type {HTMLElement | null} */ (el?.closest('.idea-screen') || null)?.dataset.screen;
  const text = el instanceof HTMLTextAreaElement ? [el.selectionStart, el.selectionEnd] : null;
  const which = ['[data-reply]', '[data-choose]', 'button[data-try]', '[type="submit"]', '.idea-form .ghost', 'summary'].find((css) =>
    el?.matches(css),
  );
  return () => {
    for (const s of $$('.idea-screen', body)) {
      const aside = $('.idea-aside', s);
      if (aside && unfolded.includes(s.dataset.screen)) aside.open = true;
      if (which === 'summary' && s.dataset.screen === list) $('summary', s)?.focus({ preventScroll: true });
    }
    if (form && !boxOf(form)) form = null;
    if (form) openForm(form, false);
    const card = box && boxOf(at);
    if (text && card) {
      const field = $('textarea', card);
      field?.focus({ preventScroll: true });
      field?.setSelectionRange(text[0], text[1]);
    } else if (which && card) ($(which, card) || $('button[data-try]', card))?.focus({ preventScroll: true });
    // The element is gone (its idea was taken away): the keys stay in the overview.
    if (el && !body.contains(document.activeElement)) $('#ideas').focus({ preventScroll: true });
    $('#ideas').scrollTop = place;
  };
}

/** A preview is the real page at its real width, scaled to its box. */
const sizes = new ResizeObserver((entries) => {
  for (const { target, contentRect } of entries) {
    const el = /** @type {HTMLElement} */ (target);
    el.style.setProperty('--scale', String(contentRect.width / Number(el.dataset.w)));
  }
});

/** What became of the answer the user sent for a screen, on the card it was about. */
function renderAnswer(/** @type {import('./model.js').Screen} */ s) {
  const answer = ideaAnswer(S.comments, s.id);
  const chose = answer?.target.idea === IDEA_ASK.CHOOSE;
  for (const el of $$('[data-idea]', $('#ideas-body'))) {
    if (el.dataset.screen !== s.id) continue;
    const mine = !!answer && el.dataset.idea === (chose ? answer.variant : '');
    const text = mine ? (chose ? TEXT.ideaSent : TEXT.ideaAsked)(commentLabel(answer)) : '';
    // Written on a change only: it is a live region.
    if ($('.idea-sent', el).textContent !== text) $('.idea-sent', el).textContent = text;
    const says = mine ? agentSays(answer) : '';
    if ($('.idea-says', el).textContent !== says) $('.idea-says', el).textContent = says;
    $('[data-reply]', el).dataset.reply = says ? answer.id : '';
    el.classList.toggle('sent', mine);
    el.classList.toggle('answered', !!says);
    // An answer on an idea that is folded away would not be seen.
    const fold = says ? el.closest('details') : null;
    if (fold && fold.dataset.opened !== says) {
      fold.open = true;
      fold.dataset.opened = says;
    }
  }
}

// ---------------------------------------------------------------- the answer

const boxOf = (/** @type {{ screen: string, idea: string }} */ at) =>
  $$('[data-idea]', $('#ideas-body')).find((el) => el.dataset.screen === at.screen && el.dataset.idea === at.idea);

/** The form of an answer in the place of the buttons of its card; a reply is below the words of the agent, and the buttons stay. */
function openForm(/** @type {Form} */ at, focus = true) {
  closeForm(false);
  const box = boxOf(at);
  if (!box) return;
  form = at;
  const label = at.reply ? TEXT.ideaReplyLabel : at.idea ? TEXT.ideaNoteLabel : TEXT.ideaOtherLabel;
  const el = document.createElement('form');
  el.className = `idea-form${at.reply ? ' reply' : ''}`;
  el.innerHTML =
    `<label>${label}<textarea></textarea></label>` +
    `<div class="idea-actions"><button type="submit" class="primary">${TEXT.ideaSend}</button><button type="button" class="ghost">${TEXT.label.cancel}</button></div>`;
  const text = $('textarea', el);
  text.rows = 3;
  text.required = !at.idea || !!at.reply;
  text.placeholder = at.idea || at.reply ? '' : TEXT.ideaOtherPlaceholder;
  text.value = at.text;
  text.oninput = () => (at.text = text.value);
  text.onkeydown = (/** @type {KeyboardEvent} */ e) => {
    if (e.key === KEY.ENTER && (e.metaKey || e.ctrlKey)) el.requestSubmit();
    if (e.key === KEY.ESCAPE) closeForm();
    e.stopPropagation();
  };
  $('.ghost', el).onclick = () => closeForm();
  el.onsubmit = (e) => {
    e.preventDefault();
    send(at);
  };
  if (at.reply) $('.idea-answer', box).after(el);
  else {
    $$('.idea-actions', box).at(-1).hidden = true;
    box.append(el);
  }
  if (!focus) return;
  box.scrollIntoView({ block: 'nearest' });
  text.focus({ preventScroll: true });
}

function closeForm(focus = true) {
  const at = form;
  form = null;
  $('.idea-form', $('#ideas-body'))?.remove();
  const box = at && boxOf(at);
  if (!box) return;
  $('.idea-actions', box).hidden = false;
  // The button to choose is gone from the idea that was just chosen.
  if (focus)
    $$(at.reply ? '[data-reply], .idea-actions button' : '.idea-actions button', box)
      .find((b) => b.offsetParent)
      ?.focus();
}

/** Tell the agent: a comment on the idea (or on the screen), or a reply in the one there is, sent at once. */
async function send(/** @type {Form} */ at) {
  const v = ideasOf(screenById(at.screen)).find((x) => x.id === at.idea);
  const note = at.text.trim();
  const button = $('.idea-form [type="submit"]', $('#ideas-body'));
  button.disabled = true;
  const sent = at.reply
    ? !!note && (await sendReply(at.reply, note))
    : await sendComment({
        screen: at.screen,
        variant: v?.id || null,
        file: v?.file || null,
        theme: S.theme || null,
        target: {
          selector: 'body',
          whole: true,
          label: v ? v.label || v.id : TEXT.ideasChosenTitle,
          idea: v ? IDEA_ASK.CHOOSE : IDEA_ASK.OTHER,
        },
        comment: v ? TEXT.ideaChoice(v.label || v.id, note) : TEXT.ideaOther(note),
      });
  button.disabled = false;
  if (sent && form === at) closeForm();
}

/** Open the overview with the answer for one idea begun (the presenter's "Choose this one"). */
export function startChoice(/** @type {string} */ screen, /** @type {string} */ idea) {
  // A link in Present can lead to a screen of another page.
  const page = S.pages.find((p) => !p.flow && p.screens?.includes(screen));
  if (page && !onPage().some((s) => s.id === screen)) setPage(page.id);
  S.compare = true;
  renderIdeas();
  const aside = boxOf({ screen, idea })?.closest('details');
  if (aside) aside.open = true;
  openForm({ screen, idea, text: '' });
}

/** Show an idea full-window: the widest shown breakpoint, on a small window the narrowest. */
function tryIdea(/** @type {string} */ screen, /** @type {string} */ idea) {
  const s = screenById(screen);
  const v = ideasOf(s).find((x) => x.id === idea);
  if (!s || !v) return;
  const ctx = viewContext();
  const bps = previewBps().filter((b) => bpShown(ctx, b.id));
  const all = bps.length ? bps : previewBps();
  const spec = makeSpec(ctx, s, v, innerWidth <= NARROW ? all[all.length - 1] : all[0], null);
  ui.openPresent(S.frames.get(spec.key) || spec);
}

/** A design file changed: the previews that show it (null: all of them) load again. */
export function reloadPreviews(/** @type {string[] | null} */ files) {
  for (const f of $$('.idea-frame iframe', $('#ideas-body'))) {
    if (!files || files.includes(f.dataset.file)) f.contentWindow?.location.reload();
  }
}

export function initIdeas() {
  $('#idea').onchange = (/** @type {any} */ e) => pick(e.target.value);
  $('#idea-new').onclick = () => pick(IDEA_VIEW.COMPARE);
  $('#ideas-close').onclick = () => {
    form = null;
    closeCompare();
  };
  $('#ideas-body').onclick = (/** @type {MouseEvent} */ e) => {
    const on = /** @type {HTMLElement | null} */ (/** @type {HTMLElement} */ (e.target).closest('[data-try], [data-choose], [data-reply]'));
    const box = /** @type {HTMLElement | null} */ (on?.closest('[data-idea]'));
    if (!on || !box) return;
    const { screen = '', idea = '' } = box.dataset;
    if (on.hasAttribute('data-try')) tryIdea(screen, idea);
    // Words begun in another form are not lost.
    else openForm({ screen, idea, text: form?.text || '', reply: on.dataset.reply });
  };
}
