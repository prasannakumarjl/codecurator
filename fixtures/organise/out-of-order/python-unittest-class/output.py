import unittest
from unittest import mock


class CartTests(unittest.TestCase):
    """Cart behaviour."""

    currency = "GBP"

    @classmethod
    def setUpClass(cls):
        cls.db = open_db()

    def setUp(self):
        self.cart = self._make()

    def tearDown(self):
        self.cart.clear()

    @classmethod
    def tearDownClass(cls):
        cls.db.close()

    def test_adds(self):
        self.cart.add("tea")
        self.assertEqual(len(self.cart.items), 1)

    @mock.patch("cart.prices.lookup", return_value=3)
    def test_prices(self, lookup):
        self.assertEqual(self.cart.price("tea"), 3)

    def _make(self):
        return Cart(self.currency)
