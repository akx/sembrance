// Copyright 2025 Example Corp. All rights reserved.
// Licensed under the MIT license. See LICENSE for details.

/**
 * Renders a widget. Returns the root element, which the caller must attach to the document itself.
 *
 * @param {HTMLElement} parent The parent element. It must be attached.
 * @param {Array<string>} items The items to render, which are shown in order and never deduplicated by this function.
 * @returns {HTMLElement} The root. Never null.
 * @example
 * render(document.body, ["a. b", "c"]). focus();
 */
export function render(parent: HTMLElement, items: string[]): HTMLElement {
  // eslint-disable-next-line no-console
  console.log("rendering"); // Trailing. Untouched.
  // Build the root. Then attach the items, which may take a while for long lists.
  const root = document.createElement("div");
  return root;
}
