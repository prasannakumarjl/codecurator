export function OrderScreen({ id }: { id: string }) {
  useEffect(() => {
    analytics.screen('order');
  }, []);
  const order = useOrder(id);
  const [tab, setTab] = useState('items');

  return <OrderView order={order} tab={tab} onTab={setTab} />;
}
