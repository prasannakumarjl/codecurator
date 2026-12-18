export function Home() {
  const onOpen = () => navigation.navigate('Orders');
  analytics.track('home');
  const navigation = useNavigation();

  return <Button onPress={onOpen} />;
}
