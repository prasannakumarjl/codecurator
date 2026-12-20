import unittest
from unittest import mock


class CartTests(unittest.TestCase):
    """Cart behaviour."""

    currency = "GBP"

    def test_adds(self):
        self.cart.add("tea")
        self.assertEqual(len(self.cart.items), 1)

    def tearDown(self):
        self.cart.clear()

    def _make(self):
        return Cart(self.currency)

    @classmethod
    def tearDownClass(cls):
        cls.db.close()

    def setUp(self):
        self.cart = self._make()

    @mock.patch("cart.prices.lookup", return_value=3)
    def test_prices(self, lookup):
        self.assertEqual(self.cart.price("tea"), 3)

    @classmethod
    def setUpClass(cls):
        cls.db = open_db()
