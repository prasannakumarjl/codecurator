import XCTest
@testable import Shop

final class CartTests: XCTestCase {
    var cart: Cart!

    override class func setUp() {
        super.setUp()
        Database.open()
    }

    override func setUpWithError() throws {
        cart = Cart()
    }

    override func tearDown() {
        cart = nil
        super.tearDown()
    }

    func testAdds() {
        cart.add(makeItem())
        XCTAssertEqual(cart.count, 1)
    }

    func testStartsEmpty() {
        XCTAssertEqual(cart.count, 0)
    }

    private func makeItem() -> Item {
        Item(name: "tea")
    }
}
