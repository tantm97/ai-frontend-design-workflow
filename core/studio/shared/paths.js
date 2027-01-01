// @ts-check
// The Studio server's paths that the browser code calls, defined once. A `/__dfw/` path written
// anywhere else in app/, overlay/ or live/ is refused by the lint (eslint.config.js). The server
// side of each route is native/src/studio/server.rs.

export const PATH = Object.freeze({
  /** The files of the design, its pages among them. */
  DESIGN_BASE: '/design/',
  /** The Design System page shown in its own frame. */
  SYSTEM_PAGE: '/__dfw/system.html',
  /** Server-Sent Events: `design`, `presence`, `comments`. */
  EVENTS: '/__dfw/events',
  MANIFEST: '/__dfw/api/manifest',
  STATE: '/__dfw/api/state',
  TOKENS: '/__dfw/api/tokens',
  COMPONENTS: '/__dfw/api/components',
  /** The addresses of the design's moving pictures (GET). */
  MOVING: '/__dfw/api/moving',
  COMMENTS: '/__dfw/api/comments',
  /** Hand every draft comment to the agent (POST). */
  COMMENTS_SEND: '/__dfw/api/comments/send',
  /** Whether a `dfw comments wait` listens for this project (GET). */
  LISTENING: '/__dfw/api/listening',
  SESSIONS: '/__dfw/api/sessions',
  SHOOT: '/__dfw/api/shoot',
  EDIT: '/__dfw/api/edit',
  UNDO: '/__dfw/api/undo',
});

/** The HTTP methods the browser code sends (the server's are `studio::http::method`). */
export const METHOD = Object.freeze({ GET: 'GET', POST: 'POST', PATCH: 'PATCH' });

/** The address of one comment (PATCH). */
export const commentPath = (/** @type {string} */ id) => `${PATH.COMMENTS}/${encodeURIComponent(id)}`;
