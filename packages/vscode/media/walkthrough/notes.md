# Notes and history next to the code

```sh
curator notes extract src     # TODOs, fix history and commented-out code into .curator/
curator why src/screens/OrderList.tsx OrderList.onPress
```

Notes are anchored to symbols, not line numbers, so they follow the code when it moves. Warnings
("never …", "must …") stay inline.
