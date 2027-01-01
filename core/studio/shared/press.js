// @ts-check
// The browser's own controls of a film or a sound. Chrome keeps a press on them to itself: the page
// gets no pointer event, and learns of it only by what the element then does.

/** Whether a person has just pressed the controls of `el`, as far as an event of `el` can tell. */
export const pressed = (/** @type {HTMLMediaElement} */ el) => el.controls && (navigator.userActivation?.isActive ?? el.matches(':focus'));

/** The film or sound with controls that a key event means: its keys (arrows, space) are its own. */
export const isPlayer = (/** @type {KeyboardEvent} */ e) => {
  const el = e.composedPath()[0];
  return el instanceof HTMLMediaElement && el.controls;
};
