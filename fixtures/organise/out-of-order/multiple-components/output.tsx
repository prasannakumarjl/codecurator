const formatTitle = (s: string) => s.toUpperCase();

function Header({ title }: { title: string }) {
  const navigation = useNavigation();

  const onBack = () => navigation.goBack();

  return <Text onPress={onBack}>{title}</Text>;
}

export function Page() {
  const [visits, setVisits] = useState(0);

  useFocusEffect(useCallback(() => setVisits((v) => v + 1), []));

  return <Header title={formatTitle(`Visits ${visits}`)} />;
}
