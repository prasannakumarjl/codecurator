const assert = require('assert');

describe('queue', function () {
  context('when empty', function () {
    specify('has no head', function () {
      assert.strictEqual(queue.head(), undefined);
    });

    beforeEach(function () {
      queue = makeQueue();
    });
  });

  after(function () {
    server.stop();
  });

  it('pushes', function () {
    queue.push(1);
    assert.strictEqual(queue.size(), 1);
  });

  before(function () {
    server.start();
  });

  function makeQueue() {
    return new Queue();
  }

  let queue;
});
