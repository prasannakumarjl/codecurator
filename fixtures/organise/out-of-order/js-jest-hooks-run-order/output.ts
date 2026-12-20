import { createCart } from '../cart';

const db = { open() {}, close() {} };

describe('cart', () => {
  let cart: ReturnType<typeof createCart>;

  beforeAll(() => {
    db.open();
  });

  beforeEach(() => {
    cart = createCart(db);
  });

  afterEach(() => {
    cart.clear();
  });

  afterAll(() => {
    db.close();
  });

  it('starts empty', () => {
    expect(cart.items).toHaveLength(0);
  });

  it('counts the same item twice', () => {
    addTwice('tea');
    expect(cart.items).toHaveLength(2);
  });

  function addTwice(item: string) {
    cart.add(item);
    cart.add(item);
  }
});
