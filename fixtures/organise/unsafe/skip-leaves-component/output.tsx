export function Greeting({ firstName, lastName }: { firstName: string; lastName: string }) {
  const onClear = () => setName('');
  const fullName = `${firstName} ${lastName}`;
  const [name, setName] = useState(fullName);

  return <Text onPress={onClear}>{name}</Text>;
}
