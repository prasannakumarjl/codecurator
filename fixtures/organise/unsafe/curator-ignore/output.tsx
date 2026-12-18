export function Feed() {
  const onRefresh = () => refetch();
  // curator-ignore: must stay here for the profiler
  const startedAt = performance.now();
  const { refetch } = useFeed();

  const [page, setPage] = useState(1);

  return <List onRefresh={onRefresh} page={page} onEnd={() => setPage(page + 1)} at={startedAt} />;
}

// curator-ignore
export function Legacy() {
  const onPress = () => setOn(true);
  const [on, setOn] = useState(false);
  return <Switch value={on} onValueChange={onPress} />;
}
