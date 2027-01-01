// @ts-check
// A comment on a page that was built anew: its selector may find nothing, the part it lay in is still there.

/**
 * The element of the first data-dfw-id in a selector, when exactly one element has that id: the
 * place a comment was made in, after the page inside it changed. Null otherwise.
 * @param {string | null | undefined} selector
 * @param {ParentNode} root
 * @returns {HTMLElement | null}
 */
export function nearest(selector, root = document) {
  const id = /\[data-dfw-id="(?:[^"\\]|\\.)*"\]/.exec(selector || '');
  const found = id ? root.querySelectorAll(id[0]) : [];
  return found.length === 1 ? /** @type {HTMLElement} */ (found[0]) : null;
}
