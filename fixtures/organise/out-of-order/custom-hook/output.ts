export function useCart() {
  const dispatch = useDispatch();
  const items = useSelector(selectCartItems);

  const [coupon, setCoupon] = useState<string | null>(null);

  const total = useMemo(() => items.reduce((s, i) => s + i.price, 0), [items]);

  const add = useCallback((item: Item) => dispatch(addItem(item)), [dispatch]);

  return { items, total, add, coupon, setCoupon };
}
