import pytest

from shop.cart import Cart

PRICES = {"tea": 3}


def test_total(cart):
    cart.add("tea")
    assert cart.total() == 3


def make_cart(prices):
    return Cart(prices)


@pytest.mark.parametrize("item", ["tea", "milk"])
def test_add(cart, item):
    cart.add(item)
    assert item in cart


def teardown_module():
    Cart.reset_registry()


@pytest.fixture
def cart():
    return make_cart(PRICES)


class TestCheckout:
    def test_pays(self, cart):
        assert cart.pay() is True


def setup_module():
    Cart.registry_open()
