const assert = require('assert');

suite('stack', function () {
  let stack;

  suiteSetup(function () {
    log.open();
  });

  setup(function () {
    stack = [];
  });

  teardown(function () {
    stack = null;
  });

  suiteTeardown(function () {
    log.close();
  });

  test('pops the last item', function () {
    stack.push(1);
    stack.push(2);
    assert.strictEqual(stack.pop(), 2);
  });
});
