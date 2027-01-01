// @ts-check
// What a page of the design is a part of, and its parts that a plain query does not reach.
import { PRESENTER } from './enums.js';

/** Whether the presenter shows this page, or a page that it is inside. */
export function presented() {
  try {
    for (let w = /** @type {Window} */ (window); ; w = w.parent) {
      if (w.name === PRESENTER) return true;
      if (w === w.parent) return false;
    }
  } catch {
    return false; // inside a page from another server
  }
}

/** The document and its open shadow roots. */
export function roots() {
  /** @type {(Document | ShadowRoot)[]} */
  const all = [document];
  for (const root of all) for (const el of root.querySelectorAll('*')) if (el.shadowRoot) all.push(el.shadowRoot);
  return all;
}
