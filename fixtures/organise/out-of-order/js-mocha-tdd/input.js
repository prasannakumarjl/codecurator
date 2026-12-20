const assert = require('assert');

suite('stack', function () {
  test('pops the last item', function () {
    stack.push(1);
    stack.push(2);
    assert.strictEqual(stack.pop(), 2);
  });

  teardown(function () {
    stack = null;
  });

  suiteSetup(function () {
    log.open();
  });

  setup(function () {
    stack = [];
  });

  suiteTeardown(function () {
    log.close();
  });

  let stack;
});
