import { createCart } from '../cart';

describe('cart', () => {
  it('starts empty', () => {
    expect(cart.items).toHaveLength(0);
  });

  afterAll(() => {
    db.close();
  });

  function addTwice(item: string) {
    cart.add(item);
    cart.add(item);
  }

  afterEach(() => {
    cart.clear();
  });

  beforeEach(() => {
    cart = createCart(db);
  });

  let cart: ReturnType<typeof createCart>;

  it('counts the same item twice', () => {
    addTwice('tea');
    expect(cart.items).toHaveLength(2);
  });

  beforeAll(() => {
    db.open();
  });
});

const db = { open() {}, close() {} };
