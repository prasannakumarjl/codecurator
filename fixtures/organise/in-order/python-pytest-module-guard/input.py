import pytest


def make_cases():
    return [1, 2]


def test_case_runs(n=None):
    assert n is None


CASES = make_cases()


@pytest.mark.parametrize("n", CASES)
def test_cases(n):
    assert n > 0
