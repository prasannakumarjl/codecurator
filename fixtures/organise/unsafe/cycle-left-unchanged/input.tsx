export function Live({ id }: { id: string }) {
  const [tick, setTick] = useState(0);
  usePolling(() => refetch(), 5000);
  const { refetch } = useOrder(id);

  return <Text onPress={() => setTick(tick + 1)}>{id}</Text>;
}
