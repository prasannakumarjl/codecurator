export function Basket({ items }: { items: Item[] }) {
  const navigation = useNavigation();

  const [cleared, setCleared] = useState(false);

  const count = items.length;

  const onClear = () => setCleared(true);
  const onCheckout = () => navigation.navigate('Checkout');

  return <Summary count={cleared ? 0 : count} onClear={onClear} onCheckout={onCheckout} />;
}
