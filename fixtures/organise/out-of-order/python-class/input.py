from dataclasses import dataclass


class Order(models.Model):
    """An order placed by a customer."""

    def __str__(self):
        return f"Order {self.pk}"

    # Total with tax.
    def total(self):
        return self._subtotal() * (1 + self.TAX)

    def _subtotal(self):
        return sum(line.price for line in self.lines.all())

    @property
    def label(self):
        return self._label

    @label.setter
    def label(self, value):
        self._label = value

    class Status(models.TextChoices):
        NEW = "new"
        PAID = "paid"

    status = models.CharField(choices=Status.choices, default=Status.NEW)
    TAX = 0.2

    @classmethod
    def create(cls, **fields):
        return cls.objects.create(**fields)

    def __init__(self, *args, **kwargs):
        super().__init__(*args, **kwargs)
        self._label = ""
