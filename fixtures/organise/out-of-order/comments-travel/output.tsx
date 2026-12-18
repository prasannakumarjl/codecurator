export function Timer({ start }: { start: number }) {
  /** Current time in ms. */
  const [now, setNow] = useState(start); // set by the interval

  // Tick every second (PROJ-12).
  // Second line of the note.
  useEffect(() => {
    const id = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(id);
  }, []);

  return <Text>{now - start}</Text>;
}
