/**
 * @template {Record<string, keyof HTMLElementTagNameMap>} Fields
 * @param {() => ParentNode | null} panel
 * @param {string} prefix
 * @param {Fields} tags
 */
export function editorFields(panel, prefix, tags) {
  /** @template {keyof Fields & string} Name @param {Name} name */
  return function field(name) {
    const selector = '[data-' + prefix + name + ']';
    const control = panel()?.querySelector(selector);
    if (control?.localName !== tags[name]) throw Error('Missing or invalid editor control ' + selector);
    return /** @type {HTMLElementTagNameMap[Fields[Name]]} */ (control);
  };
}

export function selectedFile({target}) {
  const file = target?.files?.[0];
  // Reset before the read so its completion cannot clear a newer selection.
  if (file) target.value = '';
  return file;
}

export function clickedButton({target}) {
  const button = target?.closest?.('button');
  return button?.disabled ? null : button;
}
