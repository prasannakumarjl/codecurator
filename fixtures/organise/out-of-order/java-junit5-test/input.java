package shop.cart;

import org.junit.jupiter.api.AfterEach;
import org.junit.jupiter.api.BeforeAll;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.params.ParameterizedTest;
import org.junit.jupiter.params.provider.ValueSource;

class CartTest {
    @Test
    void addsAnItem() {
        cart.add(item("tea"));
        assertEquals(1, cart.size());
    }

    private Item item(String name) {
        return new Item(name);
    }

    @AfterEach
    void clear() {
        cart.clear();
    }

    private Cart cart;

    @BeforeEach
    void setUp() {
        cart = new Cart(store);
    }

    @ParameterizedTest
    @ValueSource(ints = {1, 2, 3})
    void addsMany(int n) {
        for (int i = 0; i < n; i++) cart.add(item("tea"));
        assertEquals(n, cart.size());
    }

    @BeforeAll
    static void startStore() {
        store = Store.inMemory();
    }

    private static Store store;
}
