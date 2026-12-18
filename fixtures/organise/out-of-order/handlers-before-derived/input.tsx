export function Basket({ items }: { items: Item[] }) {
  const onClear = () => setCleared(true);
  const onCheckout = () => navigation.navigate('Checkout');

  const count = items.length;

  const navigation = useNavigation();
  const [cleared, setCleared] = useState(false);

  return <Summary count={cleared ? 0 : count} onClear={onClear} onCheckout={onCheckout} />;
}
