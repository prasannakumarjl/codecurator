export function Filters() {
  const onReset = () => { setSize(null); setColour(null); };
  const [size, setSize] = useState<string | null>(null);
  const sizeRef = useRef(null);
  const [colour, setColour] = useState<string | null>(null);
  const onApply = () => submit({ size, colour });

  return <Button onPress={onApply} onLongPress={onReset} />;
}
