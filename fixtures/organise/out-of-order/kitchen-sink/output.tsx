import React, { memo, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { FlatList, Pressable, Text, View } from 'react-native';

import Animated, { useAnimatedStyle, useSharedValue, withTiming } from 'react-native-reanimated';
import { useFocusEffect, useNavigation } from '@react-navigation/native';
import { useTranslation } from 'react-i18next';
import { useDispatch, useSelector } from 'react-redux';
import { useQuery } from '@tanstack/react-query';

import { analytics } from '../services/analytics';
import { fetchOrder } from '../api/orders';
import { usePreventDoubleTap } from '../hooks/usePreventDoubleTap';
import { useOrderSocket } from '../hooks/useOrderSocket';
import { selectCurrency, type RootState } from '../store';

import styles from './OrderDetails.styles';

type Item = { id: string; name: string; price: number; qty: number };

type Props = {
  orderId: string;
  onClose: () => void;
  testID?: string;
};

/**
 * Order details screen.
 * PROJ-4821 – rewritten for the new checkout.
 */
export const OrderDetails = memo(({ orderId, ...rest }: Props) => {
  const { testID } = rest;

  const liveStatus = useOrderSocket(orderId); // custom hook: may register effects
  const navigation = useNavigation();

  const dispatch = useDispatch();
  const currency = useSelector(selectCurrency);

  const { data: order, isLoading } = useQuery({
    queryKey: ['order', orderId],
    queryFn: () => fetchOrder(orderId),
  });

  const maxQty = order?.limits.max ?? 10;

  const [quantityLimit] = useState(maxQty); // needs a derived value: cannot go above it
  const [selectedId, setSelectedId] = useState<string | null>(() => order?.items[0]?.id ?? null);
  const listRef = useRef<FlatList<Item>>(null);
  const expanded = useSharedValue(0);

  // useMemo runs during render: it calls formatPrice, which reads `currency`
  const total = useMemo(
    () => formatPrice((order?.items ?? []).reduce((sum, item) => sum + item.price * item.qty, 0)),
    [order, currency],
  );
  const panelStyle = useAnimatedStyle(() => ({ opacity: withTiming(expanded.value) }));

  useEffect(() => {
    analytics.screen('OrderDetails', { orderId });
  }, [orderId]);

  const onTrack = () => navigation.navigate('Tracking', { orderId });

  function formatPrice(value: number) {
    return `${currency} ${value.toFixed(2)}`;
  }

  // PROJ-5120: close must always dispatch first
  const handleClose = usePreventDoubleTap(
    useCallback(() => {
      dispatch({ type: 'order/closed', orderId });
      rest.onClose();
    }, [dispatch, orderId, rest]),
  );
  const onSelect = (id: string) => {
    setSelectedId(id);
    expanded.value = withTiming(1);
  };

  // Row renderer (uses handlers declared further down)
  const renderItem = ({ item }: { item: Item }) => (
    <Pressable onPress={() => onSelect(item.id)}>
      <Text style={item.id === selectedId ? styles.selected : styles.row}>
        {item.qty} × {item.name} — {formatPrice(item.price * item.qty)}
      </Text>
    </Pressable>
  );

  if (isLoading || !order) {
    return <Text testID={testID}>Loading…</Text>;
  }

  // curator-ignore: analytics needs the exact render count here
  analytics.count('order_details_render');

  let title = `Order #${order.number} · ${liveStatus}`;
  if (order.refunded) {
    title += ' (refunded)';
  }

  const itemCount = order.items.length;

  const renderFooter = () => <Text style={styles.total}>{total} (max {quantityLimit})</Text>;

  return (
    <View testID={testID} style={styles.container}>
      <Text onPress={handleClose}>
        {title} · {itemCount} items
      </Text>
      <Animated.View style={panelStyle}>
        <FlatList ref={listRef} data={order.items} renderItem={renderItem} ListFooterComponent={renderFooter} />
      </Animated.View>
      <Pressable onPress={onTrack}>
        <Text>Track</Text>
      </Pressable>
    </View>
  );
});

function StatusPill({ status }: { status: string }) {
  const { t } = useTranslation();

  const [open, setOpen] = useState(false);

  const label = t(`status.${status}`);

  const onPress = () => setOpen((v) => !v);

  return (
    <Text onPress={onPress}>
      {label}
      {open ? ' ▲' : ' ▼'}
    </Text>
  );
}

export function useOrderBadge(orderId: string) {
  const unread = useSelector((state: RootState) => state.orders.unread[orderId] ?? 0);

  const [seen, setSeen] = useState(false);

  const badge = seen ? '' : unread > 9 ? '9+' : String(unread);

  useFocusEffect(
    useCallback(() => {
      setSeen(false);
    }, [orderId]),
  );

  const reset = useCallback(() => setSeen(true), []);

  return { badge, reset };
}

export { StatusPill };
