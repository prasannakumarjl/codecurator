import pytest

LIMIT = 1


@pytest.mark.parametrize("n", [LIMIT])
def test_first_limit(n):
    assert n == 1


def make_order():
    return {}


LIMIT = 2


def test_second(n=LIMIT):
    assert n == 2
