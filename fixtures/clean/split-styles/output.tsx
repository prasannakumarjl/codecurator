import React, {useState} from 'react';
import {Pressable, Text, View} from 'react-native';
import {styles} from './input.styles';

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
