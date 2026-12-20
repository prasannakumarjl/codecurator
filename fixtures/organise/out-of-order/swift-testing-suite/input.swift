import Testing
@testable import Shop

@Suite struct CartSuite {
    @Test func adds() {
        let cart = makeCart()
        cart.add(Item(name: "tea"))
        #expect(cart.count == 1)
    }

    func makeCart() -> Cart {
        Cart(currency: currency)
    }

    let currency = "GBP"

    init() async throws {
        try await Database.reset()
    }

    @Test("starts empty") func startsEmpty() {
        #expect(makeCart().count == 0)
    }
}
