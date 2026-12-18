import React, { useEffect, useState } from 'react';
import { View, Text as RNText, StyleSheet, type ViewStyle } from 'react-native';
import {
  formatPrice,
  formatDate,
} from '@/lib/format';
import Logo from '../assets';
import type { Order } from './types';
import './polyfills';

type Props = { order: Order; style?: ViewStyle };

export function OrderRow({ order, style }: Props) {
  const [open, setOpen] = useState(false);
  useEffect(() => setOpen(false), [order.id]);
  return (
    <View style={[styles.row, style]}>
      <Logo />
      <RNText>{formatPrice(order.total)}</RNText>
      <RNText>{formatDate(order.createdAt)}</RNText>
    </View>
  );
}

const styles = StyleSheet.create({ row: { padding: 8 } });
