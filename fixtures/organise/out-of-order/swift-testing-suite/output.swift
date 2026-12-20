import Testing
@testable import Shop

@Suite struct CartSuite {
    let currency = "GBP"

    init() async throws {
        try await Database.reset()
    }

    @Test func adds() {
        let cart = makeCart()
        cart.add(Item(name: "tea"))
        #expect(cart.count == 1)
    }

    @Test("starts empty") func startsEmpty() {
        #expect(makeCart().count == 0)
    }

    func makeCart() -> Cart {
        Cart(currency: currency)
    }
}
