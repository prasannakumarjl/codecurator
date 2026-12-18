class Point:
    def _get_x(self):
        return self._x

    # Runs when the class body runs and needs `_get_x` above it: the class is left as written.
    x = property(_get_x)
