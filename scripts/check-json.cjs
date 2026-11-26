const assert = require('node:assert/strict');
const { test } = require('node:test');
const { process: transform, MAX_LENGTH } = require('../plugins/json/core');
test('retains numbers, duplicates, key order and escape spelling', () => {
  const raw = '{"10":9223372036854775807,"2":-0,"a":1.2300e+999,"\\u0061":2}';
  const result = transform(raw);
  assert.equal(result.duplicates, 1);
  assert.equal(transform(result.output, 'compress').output, raw);
  assert.match(result.output, /9223372036854775807/);
  assert.match(transform('{"a":[1,{}]}', 'format', 4).output, /\n {8}1/);
});
test('accepts all JSON root types and rejects nonstandard syntax', () => {
  for (const raw of ['null', 'false', '0', '-0', '1e-9', '"x"', '[]', '{}', '[true,false,null,{"__proto__":3}]']) {
    assert.deepEqual(JSON.parse(transform(raw).output), JSON.parse(raw));
  }
  for (const raw of ['', 'undefined', 'NaN', '01', '+1', '1.', '1e', '[1,]', '{"a":1,}', '{a:1}', '/*x*/{}', '{}{}', '"\n"', '"\\x20"', '"\\u123"', '"oops', '\uFEFF{}']) {
    assert.throws(() => transform(raw), Error, raw);
  }
});
test('error position, one-layer escaping and limits', () => {
  assert.throws(() => transform('{\r\n "a": }'), e => e.line === 2 && e.column === 7 && e.position === 9);
  const raw = '{"path":"C:\\demo","text":"你好"}\n';
  assert.equal(transform(transform(raw, 'escape').output, 'unescape').output, raw);
  assert.equal(transform('""', 'unescape').output, '');
  assert.throws(() => transform('{}', 'unescape'), /JSON 字符串/);
  assert.throws(() => transform(' '.repeat(MAX_LENGTH + 1)), /限制/);
  assert.throws(() => transform('['.repeat(130) + '0' + ']'.repeat(130)), /嵌套/);
});
test('generated ordinary JSON agrees with native semantics', () => {
  for (let i = 0; i < 200; i++) {
    const value = { i, text: '引号 " 和反斜杠 \\ \n' + i, values: [i / 10, null, true, { nested: [i] }] };
    const raw = JSON.stringify(value);
    assert.deepEqual(JSON.parse(transform(raw).output), value);
    assert.equal(transform(transform(raw).output, 'compress').output, raw);
  }
});
