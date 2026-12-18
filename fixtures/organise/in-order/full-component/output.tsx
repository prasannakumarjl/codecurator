import React, { useCallback, useEffect, useMemo, useState } from 'react';
import { FlatList, Text, View } from 'react-native';

import { useNavigation } from '@react-navigation/native';
import { useDispatch, useSelector } from 'react-redux';
import { useQuery } from '@tanstack/react-query';

import { fetchOrders } from '../api/orders';
import { selectStoreId } from '../store/selectors';

import styles from './OrderList.styles';

type Props = {
  title: string;
};

export function OrderList({ title }: Props) {
  const navigation = useNavigation();

  const storeId = useSelector(selectStoreId);
  const dispatch = useDispatch();

  const { data: orders = [] } = useQuery({ queryKey: ['orders', storeId], queryFn: () => fetchOrders(storeId) });

  const [selectedId, setSelectedId] = useState<string | null>(null);

  const total = useMemo(() => orders.length, [orders]);

  useEffect(() => {
    dispatch({ type: 'orders/viewed', storeId });
  }, [dispatch, storeId]);

  const onOrderPress = useCallback(
    (id: string) => {
      setSelectedId(id);
      navigation.navigate('OrderDetail', { id });
    },
    [navigation],
  );

  const renderItem = ({ item }: { item: { id: string; name: string } }) => (
    <Text style={item.id === selectedId ? styles.selected : styles.row} onPress={() => onOrderPress(item.id)}>
      {item.name}
    </Text>
  );

  return (
    <View style={styles.container}>
      <Text>
        {title} ({total})
      </Text>
      <FlatList data={orders} renderItem={renderItem} keyExtractor={(o) => o.id} />
    </View>
  );
}
