import { definePlugin, defineRule } from '@oxlint/plugins';

export const conciseComments = defineRule({
  meta: { messages: { long: 'Keep the reason in 3 lines and 200 characters. Move procedures to docs/ or behavior to a test.' } },
  create(context) {
    const source = context.sourceCode;
    return {
      Program() {
        let block;
        for (const comment of source.getAllComments()) {
          if (comment.type === 'Block' && /^[*!]/.test(comment.value)) {
            block = undefined;
            continue;
          }
          const { start, end } = comment.loc;
          if (!block || start.line > block.end + 1 ||
              source.text.slice(block.offset, comment.range[0]).trim()) {
            block = { start, chars: 0, reported: false, end: end.line, offset: comment.range[1] };
          }
          block.end = end.line;
          block.offset = comment.range[1];
          for (const line of comment.value.split('\n')) block.chars += [...line.trim()].length;
          if (!block.reported && (end.line - block.start.line >= 3 || block.chars > 200)) {
            context.report({ loc: { start: block.start, end }, messageId: 'long' });
            block.reported = true;
          }
        }
      },
    };
  },
});

export default definePlugin({ meta: { name: 'garden' }, rules: { 'concise-comments': conciseComments } });
