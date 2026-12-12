import { describe, it } from 'node:test';
import { RuleTester } from 'oxlint/plugins-dev';
import { conciseComments } from '../garden-lint.mjs';

RuleTester.describe = describe;
RuleTester.it = it;
new RuleTester().run('concise-comments', conciseComments, {
  valid: [
    'const sample = `// a\n// b\n// c\n// d`;',
    '/**\n * @param {string} value\n * @returns {string}\n */\nfunction id(value) { return value; }',
    '// a\n// b\n\n// c\n// d',
    '// a\n// b\nwork(); // c\n// d',
    '// ' + '語'.repeat(200),
  ],
  invalid: [
    { code: 'work();\r\n// a\r\n// b\r\n/* c\r\nd */', errors: [{ messageId: 'long', line: 2 }] },
    { code: '// ' + '語'.repeat(201), errors: [{ messageId: 'long', line: 1 }] },
  ],
});
