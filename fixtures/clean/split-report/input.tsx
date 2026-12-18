import React, {useState} from 'react';
import {Pressable, StyleSheet, Text, View} from 'react-native';
import {colors} from '../theme/colors';
import {spacing as space} from '../theme/spacing';

export function OrderCard({order, onOpen}: {order: {id: string; total: number}; onOpen: (id: string) => void}) {
  const [open, setOpen] = useState(false);

  const onPress = () => {
    setOpen(!open);
    onOpen(order.id);
  };

  const handleLongPress = () => {
    setOpen(false);
  };

  const renderHeader = () => (
    <View style={styles.header}>
      <Text style={styles.title}>Order {order.id}</Text>
    </View>
  );

  const renderTotal = () => (
    <View style={styles.row}>
      <Text>{order.total}</Text>
      <Text>{open ? 'open' : 'closed'}</Text>
    </View>
  );

  return (
    <Pressable onPress={onPress} onLongPress={handleLongPress} style={styles.card}>
      {renderHeader()}
      {renderTotal()}
    </Pressable>
  );
}

// Card layout; keep in sync with the list row.
const styles = StyleSheet.create({
  card: {
    padding: space.md,
    backgroundColor: colors.white,
  },
  header: {
    flexDirection: 'row',
  },
  title: {
    fontSize: 16,
  },
  row: {
    flexDirection: 'row',
    justifyContent: 'space-between',
  },
});
