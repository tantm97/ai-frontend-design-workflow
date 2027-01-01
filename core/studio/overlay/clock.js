// @ts-check
// The browser's own timers and animation frames for the overlay: those of the page are held while
// its frame rests (studio/quiet/hold.js), and the overlay's work must not wait with them.
const own = globalThis.window?.__dfwQuiet?.own ?? globalThis;

export const setTimeout = (/** @type {() => void} */ work, /** @type {number} */ ms) => own.setTimeout(work, ms);
export const clearTimeout = (/** @type {any} */ id) => own.clearTimeout(id);
export const requestAnimationFrame = (/** @type {FrameRequestCallback} */ work) => own.requestAnimationFrame(work);
export const cancelAnimationFrame = (/** @type {number} */ id) => own.cancelAnimationFrame(id);
