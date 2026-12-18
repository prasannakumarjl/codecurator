export function Price({ amount }: { amount: number }) {
  const format = (value: number) => `${currency} ${value.toFixed(2)}`;
  const [currency] = useState('GBP');
  const label = useMemo(() => format(amount), [amount]);

  return <Text>{label}</Text>;
}
