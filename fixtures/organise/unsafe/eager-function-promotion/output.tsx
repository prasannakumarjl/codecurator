export function Cart({ items }: { items: Item[] }) {
  const taxRate = 0.2;

  const computeTotal = () => items.reduce((sum, i) => sum + i.price, 0) * (1 + taxRate);

  const [total, setTotal] = useState(computeTotal);

  const onRefresh = () => setTotal(computeTotal());

  return <Text onPress={onRefresh}>{total}</Text>;
}
