function Header({ title }: { title: string }) {
  const onBack = () => navigation.goBack();
  const navigation = useNavigation();

  return <Text onPress={onBack}>{title}</Text>;
}

const formatTitle = (s: string) => s.toUpperCase();

export function Page() {
  useFocusEffect(useCallback(() => setVisits((v) => v + 1), []));
  const [visits, setVisits] = useState(0);

  return <Header title={formatTitle(`Visits ${visits}`)} />;
}
