package shop

import org.junit.jupiter.api.AfterEach
import org.junit.jupiter.api.BeforeEach
import org.junit.jupiter.api.Test

class CartTest {
    private lateinit var cart: Cart

    @Test
    fun `adds an item`() {
        cart.add(item())
        assertEquals(1, cart.size)
    }

    private fun item() = Item("tea")

    @AfterEach
    fun tearDown() {
        cart.clear()
    }

    @Test
    fun `starts empty`() {
        assertEquals(0, cart.size)
    }

    @BeforeEach
    fun setUp() {
        cart = Cart()
    }

    companion object {
        const val CURRENCY = "GBP"
    }
}
