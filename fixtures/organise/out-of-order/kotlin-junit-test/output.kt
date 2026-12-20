package shop

import org.junit.jupiter.api.AfterEach
import org.junit.jupiter.api.BeforeEach
import org.junit.jupiter.api.Test

class CartTest {
    private lateinit var cart: Cart

    @BeforeEach
    fun setUp() {
        cart = Cart()
    }

    @AfterEach
    fun tearDown() {
        cart.clear()
    }

    @Test
    fun `adds an item`() {
        cart.add(item())
        assertEquals(1, cart.size)
    }

    @Test
    fun `starts empty`() {
        assertEquals(0, cart.size)
    }

    private fun item() = Item("tea")

    companion object {
        const val CURRENCY = "GBP"
    }
}
