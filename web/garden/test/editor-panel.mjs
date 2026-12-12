export function editorPanel(node) {
  const fields = new Map();
  return {
    set innerHTML(markup) {
      fields.clear();
      for (const [tag, localName] of markup.matchAll(/<(\w+)\b[^>]*>/g)) {
        const element = {...node(), localName};
        for (const [attribute] of tag.matchAll(/\bdata-[\w-]+/g)) fields.set('[' + attribute + ']', element);
        if (tag.includes('role="status"')) fields.set('[role=status]', element);
      }
    },
    querySelector(selector) { return fields.get(selector) ?? null; }
  };
}
