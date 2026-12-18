export function Status({ code, enabled }: { code: number; enabled: boolean }) {
  const onRetry = () => setAttempts(attempts + 1);
  let message = 'OK';
  if (enabled) {
    useEffect(() => {}, []);
  }
  const [attempts, setAttempts] = useState(0);
  if (code >= 400) {
    message = 'Failed';
  }

  return <Text onPress={onRetry}>{message} {attempts}</Text>;
}
