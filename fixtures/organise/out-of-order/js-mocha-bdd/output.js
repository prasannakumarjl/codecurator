const assert = require('assert');

describe('queue', function () {
  let queue;

  before(function () {
    server.start();
  });

  after(function () {
    server.stop();
  });

  context('when empty', function () {
    beforeEach(function () {
      queue = makeQueue();
    });

    specify('has no head', function () {
      assert.strictEqual(queue.head(), undefined);
    });
  });

  it('pushes', function () {
    queue.push(1);
    assert.strictEqual(queue.size(), 1);
  });

  function makeQueue() {
    return new Queue();
  }
});
