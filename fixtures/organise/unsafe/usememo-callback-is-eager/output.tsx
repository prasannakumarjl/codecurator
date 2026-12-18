export function Price({ amount }: { amount: number }) {
  const [currency] = useState('GBP');

  const format = (value: number) => `${currency} ${value.toFixed(2)}`;

  const label = useMemo(() => format(amount), [amount]);

  return <Text>{label}</Text>;
}
